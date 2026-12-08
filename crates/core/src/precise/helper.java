// The precise level of the DeepScannerr call graph for Java: asks the Java
// compiler of the JDK it runs on which method each call of a project
// reaches, and prints it as JSON on standard output. It parses the sources
// and works out their types, and never generates a class file; annotation
// processing is off and the class path is empty, so nothing of the project
// is loaded or run. Written for Java 11, with the JDK only.
//
// Usage: java DeepScannerrJava.java probe
//        java DeepScannerrJava.java check <directory>
//
// <directory> holds `files`, one path on each line, relative to the scanned
// directory with "/", and for the line counted n from 0 a file named n that
// holds the text of that source as UTF-8. Nothing else is read.

import com.sun.source.tree.*;
import com.sun.source.util.*;
import java.io.FileDescriptor;
import java.io.FileOutputStream;
import java.io.OutputStreamWriter;
import java.io.Writer;
import java.lang.reflect.Method;
import java.net.URI;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.Paths;
import java.util.*;
import javax.lang.model.element.Element;
import javax.lang.model.element.ElementKind;
import javax.lang.model.element.ExecutableElement;
import javax.lang.model.element.Modifier;
import javax.lang.model.element.PackageElement;
import javax.lang.model.element.TypeElement;
import javax.lang.model.element.VariableElement;
import javax.lang.model.type.*;
import javax.lang.model.util.ElementFilter;
import javax.lang.model.util.Elements;
import javax.tools.*;

final class DeepScannerrJava {
    public static void main(String[] args) {
        String out;
        if (args.length == 1 && args[0].equals("probe")) {
            out = "{\"java\":" + quote(Runtime.version().toString())
                + ",\"home\":" + quote(System.getProperty("java.home", ""))
                + ",\"compiler\":" + (ToolProvider.getSystemJavaCompiler() != null) + "}\n";
        } else if (args.length == 2 && args[0].equals("check")) {
            JavaCompiler compiler = ToolProvider.getSystemJavaCompiler();
            if (compiler == null) {
                System.exit(3);
                return;
            }
            try {
                out = new Checker(compiler).check(Paths.get(args[1]));
            } catch (Throwable failure) {
                // What went wrong is not printed: it may quote the code.
                System.exit(5);
                return;
            }
        } else {
            System.exit(2);
            return;
        }
        try {
            Writer writer = new OutputStreamWriter(new FileOutputStream(FileDescriptor.out), StandardCharsets.UTF_8);
            writer.write(out);
            writer.flush();
        } catch (Exception failure) {
            System.exit(4);
        }
        System.exit(0);
    }

    static String quote(String text) {
        StringBuilder out = new StringBuilder("\"");
        for (int i = 0; i < text.length(); i++) {
            char c = text.charAt(i);
            if (c == '"' || c == '\\') {
                out.append('\\').append(c);
            } else if (c < 0x20) {
                out.append(String.format("\\u%04x", (int) c));
            } else {
                out.append(c);
            }
        }
        return out.append('"').toString();
    }

    static void strings(StringBuilder out, Iterable<String> values) {
        out.append('[');
        String separator = "";
        for (String value : values) {
            out.append(separator).append(quote(value));
            separator = ",";
        }
        out.append(']');
    }

    // A source held in memory, named by its path in the scanned directory.
    static final class Source extends SimpleJavaFileObject {
        final String path;
        final String text;
        // Where each line feed of the text is.
        final int[] feeds;

        Source(String path, String text) throws Exception {
            super(new URI("mem", null, "/" + path, null), JavaFileObject.Kind.SOURCE);
            this.path = path;
            this.text = text;
            int[] found = new int[text.length()];
            int count = 0;
            for (int i = 0; i < text.length(); i++) {
                if (text.charAt(i) == '\n') {
                    found[count++] = i;
                }
            }
            feeds = Arrays.copyOf(found, count);
        }

        @Override
        public CharSequence getCharContent(boolean ignoreEncodingErrors) {
            return text;
        }

        // The line a place of the text is at, counted as the scan counts
        // it: one more than the line feeds before it. The line map of the
        // compiler is not used: it also ends a line at a carriage return
        // and at a line feed written as a Unicode escape.
        int line(long offset) {
            int low = 0;
            int high = feeds.length;
            while (low < high) {
                int middle = (low + high) >>> 1;
                if (feeds[middle] < offset) {
                    low = middle + 1;
                } else {
                    high = middle;
                }
            }
            return low + 1;
        }
    }

    // Where a method or a constructor is written.
    static final class Place {
        final String file;
        final int line;
        final boolean body;
        // The names it calls that the compiler does not settle.
        final TreeSet<String> open = new TreeSet<>();

        Place(String file, int line, boolean body) {
            this.file = file;
            this.line = line;
            this.body = body;
        }

        String key() {
            return file + "\n" + line;
        }
    }

    static final class Checker {
        static final List<String> OPTIONS = Arrays.asList(
            // No annotation processor is looked for or run.
            "-proc:none",
            "-implicit:none",
            "-Xlint:none",
            "-nowarn",
            "-Xmaxerrs", "100000000",
            "-Xmaxwarns", "0",
            // The types are worked out also after an error: a dependency
            // that is not there is the usual case.
            "-XDshould-stop.ifError=FLOW",
            "-XDshouldStopPolicyIfError=FLOW");

        final JavaCompiler compiler;
        final Map<URI, Source> sources = new HashMap<>();
        Trees trees;
        Elements elements;
        javax.lang.model.util.Types types;
        SourcePositions positions;
        Method startOf;
        Method endOf;
        boolean withUnit;

        // The files nothing is linked of: those with a syntax error, and
        // those where a name stands for another class than the one the
        // file imports.
        final Set<URI> unread = new HashSet<>();
        // The names each file imports from a class that is not known.
        final Map<URI, Set<String>> hidden = new HashMap<>();
        // The files that import every static member of a class that is not
        // known: any name used there without saying on what may be one of
        // its methods.
        final Set<URI> starred = new HashSet<>();
        // The classes the project declares, those without a name included.
        final Set<TypeElement> classes = new LinkedHashSet<>();
        // Those declared in a file that is not read.
        final Set<TypeElement> distrusted = new HashSet<>();
        final Map<ExecutableElement, Place> declared = new LinkedHashMap<>();
        // The methods with a body, by name.
        final Map<String, List<ExecutableElement>> bodies = new HashMap<>();
        // The names of the methods of the classes that descend from a type
        // that is not known: such a class may override more than it shows.
        final Set<String> incomplete = new HashSet<>();
        final Map<TypeElement, Boolean> unknown = new HashMap<>();
        final Map<TypeElement, Set<TypeElement>> ancestors = new HashMap<>();
        final Map<TypeElement, List<TypeElement>> heirs = new HashMap<>();
        final Map<List<Object>, List<Place>> overriding = new HashMap<>();
        // The methods and receivers for which a method of the same name
        // may override or not: it takes something of a type not known.
        final Set<List<Object>> unsure = new HashSet<>();
        final Map<TypeElement, Set<String>> rivals = new HashMap<>();
        // Each edge as the line of JSON it is printed as, sorted.
        final TreeMap<List<Object>, String> edges = new TreeMap<>(Checker::order);

        Checker(JavaCompiler compiler) {
            this.compiler = compiler;
        }

        @SuppressWarnings("unchecked")
        static int order(List<Object> left, List<Object> right) {
            for (int i = 0; i < left.size(); i++) {
                int order = ((Comparable<Object>) left.get(i)).compareTo(right.get(i));
                if (order != 0) {
                    return order;
                }
            }
            return 0;
        }

        String check(Path directory) throws Exception {
            List<String> paths = Files.readAllLines(directory.resolve("files"), StandardCharsets.UTF_8);
            List<Source> all = new ArrayList<>();
            for (int i = 0; i < paths.size(); i++) {
                byte[] bytes = Files.readAllBytes(directory.resolve(Integer.toString(i)));
                Source source = new Source(paths.get(i), new String(bytes, StandardCharsets.UTF_8));
                sources.put(source.toUri(), source);
                all.add(source);
            }
            DiagnosticListener<JavaFileObject> silent = diagnostic -> { };
            StandardJavaFileManager manager = compiler.getStandardFileManager(silent, Locale.ROOT, StandardCharsets.UTF_8);
            // Nothing outside the JDK is read: no class, no source, no processor.
            manager.setLocation(StandardLocation.CLASS_PATH, Collections.emptyList());
            manager.setLocation(StandardLocation.SOURCE_PATH, Collections.emptyList());
            manager.setLocation(StandardLocation.ANNOTATION_PROCESSOR_PATH, Collections.emptyList());

            // A class that two files declare would be read from one of them
            // only, whichever comes first: all of them are left out.
            JavacTask first = (JavacTask) compiler.getTask(Writer.nullWriter(), manager, silent, OPTIONS, null, all);
            Map<String, Set<URI>> declaring = new HashMap<>();
            for (CompilationUnitTree unit : first.parse()) {
                String pack = unit.getPackageName() == null ? "" : unit.getPackageName().toString();
                for (Tree type : unit.getTypeDecls()) {
                    if (type instanceof ClassTree) {
                        String name = pack + "." + ((ClassTree) type).getSimpleName();
                        declaring.computeIfAbsent(name, key -> new HashSet<>()).add(unit.getSourceFile().toUri());
                    }
                }
            }
            Set<URI> twice = new HashSet<>();
            for (Set<URI> files : declaring.values()) {
                if (files.size() > 1) {
                    twice.addAll(files);
                }
            }
            List<Source> kept = new ArrayList<>();
            TreeSet<String> leftOut = new TreeSet<>();
            for (Source source : all) {
                if (twice.contains(source.toUri())) {
                    leftOut.add(source.path);
                } else {
                    kept.add(source);
                }
            }
            // With every file left out there is nothing to ask the compiler.
            if (kept.isEmpty()) {
                StringBuilder none = new StringBuilder("{\"packages\":0,\"failed\":[],\"left_out\":");
                strings(none, leftOut);
                return none.append(",\"edges\":[],\"functions\":[]}\n").toString();
            }

            // The files the compiler finds an error in. What it says of
            // them is never read: it may quote the code. With a listener
            // the older JDKs also keep where each tree ends.
            Set<URI> mistaken = new HashSet<>();
            DiagnosticListener<JavaFileObject> listener = diagnostic -> {
                if (diagnostic.getKind() == Diagnostic.Kind.ERROR && diagnostic.getSource() != null) {
                    mistaken.add(diagnostic.getSource().toUri());
                }
            };
            JavacTask task = (JavacTask) compiler.getTask(Writer.nullWriter(), manager, listener, OPTIONS, null, kept);
            List<CompilationUnitTree> units = new ArrayList<>();
            for (CompilationUnitTree unit : task.parse()) {
                units.add(unit);
            }
            unread.addAll(mistaken);
            // Types only: no class file is ever generated.
            task.analyze();
            trees = Trees.instance(task);
            elements = task.getElements();
            types = task.getTypes();
            positions = trees.getSourcePositions();
            // The positions are asked for by name: the methods that take
            // the compilation unit are the only ones of the older JDKs and
            // are to be removed from the newer ones.
            try {
                startOf = SourcePositions.class.getMethod("getStartPosition", Tree.class);
                endOf = SourcePositions.class.getMethod("getEndPosition", Tree.class);
            } catch (NoSuchMethodException older) {
                startOf = SourcePositions.class.getMethod("getStartPosition", CompilationUnitTree.class, Tree.class);
                endOf = SourcePositions.class.getMethod("getEndPosition", CompilationUnitTree.class, Tree.class);
                withUnit = true;
            }

            for (CompilationUnitTree unit : units) {
                new Imports().scan(unit, null);
            }
            for (CompilationUnitTree unit : units) {
                new Declarations(source(unit)).scan(unit, null);
            }
            // Two methods written on one line cannot be told apart by the
            // line: neither is linked.
            Map<String, Integer> written = new HashMap<>();
            for (Place place : declared.values()) {
                written.merge(place.key(), 1, Integer::sum);
            }
            declared.values().removeIf(place -> written.get(place.key()) > 1);
            for (Map.Entry<ExecutableElement, Place> method : declared.entrySet()) {
                if (method.getValue().body) {
                    String name = method.getKey().getSimpleName().toString();
                    bodies.computeIfAbsent(name, key -> new ArrayList<>()).add(method.getKey());
                }
            }
            for (TypeElement type : classes) {
                for (TypeElement ancestor : ancestors(type)) {
                    heirs.computeIfAbsent(ancestor, key -> new ArrayList<>()).add(type);
                }
                if (doubtful(type.asType())) {
                    for (ExecutableElement method : ElementFilter.methodsIn(type.getEnclosedElements())) {
                        incomplete.add(method.getSimpleName().toString());
                    }
                }
            }
            for (CompilationUnitTree unit : units) {
                if (!unread.contains(unit.getSourceFile().toUri())) {
                    new Calls(source(unit)).scan(unit, null);
                }
            }

            TreeSet<String> packages = new TreeSet<>();
            TreeSet<String> failed = new TreeSet<>();
            for (CompilationUnitTree unit : units) {
                String pack = unit.getPackageName() == null ? "(default package)" : unit.getPackageName().toString();
                packages.add(pack);
                if (mistaken.contains(unit.getSourceFile().toUri())) {
                    failed.add(pack);
                }
            }
            StringBuilder out = new StringBuilder();
            out.append("{\"packages\":").append(packages.size()).append(",\"failed\":");
            strings(out, failed);
            out.append(",\"left_out\":");
            strings(out, leftOut);
            out.append(",\"edges\":[").append(String.join(",", edges.values())).append("],\"functions\":[");
            TreeMap<List<Object>, String> functions = new TreeMap<>(Checker::order);
            for (Place place : declared.values()) {
                StringBuilder function = new StringBuilder();
                function.append("{\"file\":").append(quote(place.file)).append(",\"line\":").append(place.line)
                    .append(",\"resolved\":true,\"open\":");
                strings(function, place.open);
                functions.put(Arrays.asList(place.file, place.line), function.append('}').toString());
            }
            return out.append(String.join(",", functions.values())).append("]}\n").toString();
        }

        Source source(CompilationUnitTree unit) {
            return sources.get(unit.getSourceFile().toUri());
        }

        long position(Method method, CompilationUnitTree unit, Tree tree) {
            try {
                return (Long) (withUnit ? method.invoke(positions, unit, tree) : method.invoke(positions, tree));
            } catch (ReflectiveOperationException failure) {
                throw new IllegalStateException(failure);
            }
        }

        // False for what the compiler added, such as the call of the
        // constructor of the superclass nobody wrote: it has no end, and
        // its start is the place of something else.
        boolean written(CompilationUnitTree unit, Tree tree) {
            return position(startOf, unit, tree) >= 0 && position(endOf, unit, tree) >= 0;
        }

        int line(CompilationUnitTree unit, Tree tree) {
            return source(unit).line(position(startOf, unit, tree));
        }

        static TypeElement owner(Element element) {
            Element enclosing = element.getEnclosingElement();
            return enclosing instanceof TypeElement ? (TypeElement) enclosing : null;
        }

        // The class or the interface a type is, when it is one.
        static TypeElement element(TypeMirror type) {
            if (type == null || type.getKind() != TypeKind.DECLARED) {
                return null;
            }
            Element element = ((DeclaredType) type).asElement();
            return element instanceof TypeElement ? (TypeElement) element : null;
        }

        // A class with everything it extends or implements, as far as it is known.
        Set<TypeElement> ancestors(TypeElement type) {
            Set<TypeElement> found = ancestors.get(type);
            if (found == null) {
                found = new LinkedHashSet<>();
                Deque<TypeElement> left = new ArrayDeque<>();
                left.add(type);
                while (!left.isEmpty()) {
                    TypeElement next = left.remove();
                    if (found.add(next)) {
                        List<TypeMirror> above = new ArrayList<>(next.getInterfaces());
                        above.add(next.getSuperclass());
                        for (TypeMirror parent : above) {
                            if (element(parent) != null) {
                                left.add(element(parent));
                            }
                        }
                    }
                }
                ancestors.put(type, found);
            }
            return found;
        }

        // Whether a class extends or implements, directly or not, a type
        // the compiler does not know, or is declared in a file that is not
        // read.
        boolean unknownAncestor(TypeElement type) {
            Boolean known = unknown.get(type);
            if (known == null) {
                known = false;
                for (TypeElement ancestor : ancestors(type)) {
                    List<TypeMirror> above = new ArrayList<>(ancestor.getInterfaces());
                    above.add(ancestor.getSuperclass());
                    for (TypeMirror parent : above) {
                        known = known || parent.getKind() == TypeKind.ERROR;
                    }
                    known = known || distrusted.contains(ancestor);
                }
                unknown.put(type, known);
            }
            return known;
        }

        // Whether a type, or something it is made of or descends from, is
        // not known to the compiler: what it says of a call on such a
        // value, or with it, is then a guess.
        boolean doubtful(TypeMirror type) {
            return doubtful(type, new HashSet<>(), 0);
        }

        boolean doubtful(TypeMirror type, Set<Element> seen, int depth) {
            if (type == null) {
                return true;
            }
            if (depth > 32) {
                return false;
            }
            List<TypeMirror> parts = new ArrayList<>();
            switch (type.getKind()) {
                case ERROR:
                    return true;
                case DECLARED:
                    if (element(type) == null || unknownAncestor(element(type))) {
                        return true;
                    }
                    parts.addAll(((DeclaredType) type).getTypeArguments());
                    break;
                case ARRAY:
                    parts.add(((ArrayType) type).getComponentType());
                    break;
                case TYPEVAR:
                    if (seen.add(((TypeVariable) type).asElement())) {
                        parts.add(((TypeVariable) type).getUpperBound());
                    }
                    break;
                case WILDCARD:
                    if (((WildcardType) type).getExtendsBound() != null) {
                        parts.add(((WildcardType) type).getExtendsBound());
                    }
                    if (((WildcardType) type).getSuperBound() != null) {
                        parts.add(((WildcardType) type).getSuperBound());
                    }
                    break;
                case INTERSECTION:
                    parts.addAll(((IntersectionType) type).getBounds());
                    break;
                case UNION:
                    parts.addAll(((UnionType) type).getAlternatives());
                    break;
                default:
                    break;
            }
            for (TypeMirror part : parts) {
                if (doubtful(part, seen, depth + 1)) {
                    return true;
                }
            }
            return false;
        }

        // Whether a method takes something of a type that is not known:
        // what the compiler says it overrides, and whether a call fits
        // it, is then a guess.
        boolean doubtfulParameters(ExecutableElement method) {
            for (VariableElement parameter : method.getParameters()) {
                if (doubtful(parameter.asType())) {
                    return true;
                }
            }
            return false;
        }

        // The names of the methods a class has or inherits (`<init>` for
        // its constructors) of which one takes something of a type that
        // is not known: which of them a call reaches is then a guess.
        Set<String> rivals(TypeElement type) {
            Set<String> found = rivals.get(type);
            if (found == null) {
                found = new HashSet<>();
                // Not through the members the compiler lists for the class:
                // it leaves out one of two that it takes for the same.
                for (TypeElement ancestor : ancestors(type)) {
                    for (Element member : ancestor.getEnclosedElements()) {
                        if (member instanceof ExecutableElement && doubtfulParameters((ExecutableElement) member)) {
                            found.add(member.getSimpleName().toString());
                        }
                    }
                }
                rivals.put(type, found);
            }
            return found;
        }

        // The methods with a body that may run in place of `method` when
        // it is called on a value of the type `receiver`: those that
        // override it in a class or an interface of the project that is of
        // that type, and those such a class inherits from a class that is
        // not of that type.
        List<Place> overriders(ExecutableElement method, TypeElement receiver) {
            List<Object> key = Arrays.asList(method, receiver);
            List<Place> found = overriding.get(key);
            if (found != null) {
                return found;
            }
            String name = method.getSimpleName().toString();
            Set<ExecutableElement> methods = new LinkedHashSet<>();
            for (ExecutableElement candidate : bodies.getOrDefault(name, Collections.emptyList())) {
                TypeElement type = owner(candidate);
                if (candidate == method || type == null || !ancestors(type).contains(receiver)) {
                    continue;
                }
                if (doubtfulParameters(candidate)) {
                    unsure.add(key);
                } else if (elements.overrides(candidate, method, type)) {
                    methods.add(candidate);
                }
            }
            for (TypeElement heir : heirs.getOrDefault(receiver, Collections.emptyList())) {
                TypeElement parent = heir.getKind().isClass() ? element(heir.getSuperclass()) : null;
                boolean inherited = false;
                for (; parent != null && !inherited; parent = element(parent.getSuperclass())) {
                    for (ExecutableElement candidate : ElementFilter.methodsIn(parent.getEnclosedElements())) {
                        if (inherited || candidate == method || !candidate.getSimpleName().contentEquals(name)) {
                            continue;
                        }
                        if (doubtfulParameters(candidate)) {
                            unsure.add(key);
                        } else if (elements.overrides(candidate, method, heir)) {
                            inherited = true;
                            Place place = declared.get(candidate);
                            if (place != null && place.body) {
                                methods.add(candidate);
                            }
                        }
                    }
                }
            }
            found = new ArrayList<>();
            for (ExecutableElement overrider : methods) {
                found.add(declared.get(overrider));
            }
            overriding.put(key, found);
            return found;
        }

        // Reads the imports of one file that name something the compiler
        // does not know. A method imported by name from such a class hides
        // the others of that name: a call of it is not settled. When every
        // static member of such a class is imported, no name used without
        // saying on what is settled, but those of the classes the call is
        // written in. An older
        // compiler takes the name of a class imported so for a class of
        // the same name that it does know, of the package or of java.lang:
        // nothing of a file where that happens is linked.
        final class Imports extends TreePathScanner<Void, Void> {
            final Set<String> missing = new HashSet<>();
            final Set<String> own = new HashSet<>();

            @Override
            public Void visitCompilationUnit(CompilationUnitTree unit, Void unused) {
                URI file = unit.getSourceFile().toUri();
                for (Tree type : unit.getTypeDecls()) {
                    if (type instanceof ClassTree) {
                        own.add(((ClassTree) type).getSimpleName().toString());
                    }
                }
                for (ImportTree imported : unit.getImports()) {
                    if (!(imported.getQualifiedIdentifier() instanceof MemberSelectTree)) {
                        continue;
                    }
                    MemberSelectTree named = (MemberSelectTree) imported.getQualifiedIdentifier();
                    String name = named.getIdentifier().toString();
                    TreePath path = new TreePath(new TreePath(getCurrentPath(), imported), named);
                    if (name.equals("*")) {
                        if (imported.isStatic()
                            && doubtful(trees.getTypeMirror(new TreePath(path, named.getExpression())))) {
                            starred.add(file);
                        }
                        continue;
                    }
                    if (imported.isStatic()) {
                        if (doubtful(trees.getTypeMirror(new TreePath(path, named.getExpression())))) {
                            hidden.computeIfAbsent(file, key -> new HashSet<>()).add(name);
                        }
                    } else if (element(trees.getTypeMirror(path)) == null
                        && !(trees.getElement(path) instanceof TypeElement
                            && trees.getElement(path).asType().getKind() == TypeKind.DECLARED)) {
                        missing.add(name);
                    }
                }
                return missing.isEmpty() ? null : super.visitCompilationUnit(unit, unused);
            }

            @Override
            public Void visitImport(ImportTree tree, Void unused) {
                return null;
            }

            @Override
            public Void visitIdentifier(IdentifierTree tree, Void unused) {
                String name = tree.getName().toString();
                if (missing.contains(name) && !own.contains(name)) {
                    Element element = trees.getElement(getCurrentPath());
                    if (element instanceof TypeElement && element.asType().getKind() == TypeKind.DECLARED
                        && element.getEnclosingElement() instanceof PackageElement) {
                        unread.add(getCurrentPath().getCompilationUnit().getSourceFile().toUri());
                    }
                }
                return null;
            }
        }

        // Finds what the project declares: classes, methods and constructors.
        final class Declarations extends TreePathScanner<Void, Void> {
            final Source source;

            Declarations(Source source) {
                this.source = source;
            }

            @Override
            public Void visitClass(ClassTree tree, Void unused) {
                Element element = trees.getElement(getCurrentPath());
                if (element instanceof TypeElement) {
                    classes.add((TypeElement) element);
                    if (unread.contains(source.toUri())) {
                        distrusted.add((TypeElement) element);
                    }
                }
                return super.visitClass(tree, unused);
            }

            @Override
            public Void visitMethod(MethodTree tree, Void unused) {
                CompilationUnitTree unit = getCurrentPath().getCompilationUnit();
                Element element = trees.getElement(getCurrentPath());
                // Not what the compiler adds: the constructor nobody wrote,
                // what a record or an enum is given.
                if (!unread.contains(source.toUri()) && element instanceof ExecutableElement
                    && elements.getOrigin(element) == Elements.Origin.EXPLICIT && written(unit, tree)) {
                    declared.put((ExecutableElement) element, new Place(source.path, line(unit, tree), tree.getBody() != null));
                }
                return super.visitMethod(tree, unused);
            }
        }

        // Links the calls of one file.
        final class Calls extends TreePathScanner<Void, Void> {
            final Source source;
            // The methods the place being read is written in, innermost first.
            final Deque<Place> callers = new ArrayDeque<>();

            Calls(Source source) {
                this.source = source;
            }

            @Override
            public Void visitMethod(MethodTree tree, Void unused) {
                Element element = trees.getElement(getCurrentPath());
                Place place = element instanceof ExecutableElement ? declared.get(element) : null;
                if (place == null) {
                    // Added by the compiler, or one of two on a line.
                    return null;
                }
                callers.push(place);
                try {
                    return super.visitMethod(tree, unused);
                } finally {
                    callers.pop();
                }
            }

            @Override
            public Void visitMethodInvocation(MethodInvocationTree tree, Void unused) {
                ExpressionTree select = tree.getMethodSelect();
                if (written(getCurrentPath().getCompilationUnit(), tree)) {
                    Element element = trees.getElement(getCurrentPath());
                    if (select instanceof IdentifierTree) {
                        // this(...) and super(...) are found here too: they call a constructor.
                        call(tree, ((IdentifierTree) select).getName().toString(), element, null, null, true, false, tree.getArguments());
                    } else if (select instanceof MemberSelectTree) {
                        ExpressionTree on = ((MemberSelectTree) select).getExpression();
                        boolean parent = (on instanceof IdentifierTree && ((IdentifierTree) on).getName().contentEquals("super"))
                            || (on instanceof MemberSelectTree && ((MemberSelectTree) on).getIdentifier().contentEquals("super"));
                        TreePath path = new TreePath(new TreePath(getCurrentPath(), select), on);
                        TypeMirror receiver = trees.getTypeMirror(path);
                        if (receiver == null && trees.getElement(path) instanceof TypeElement) {
                            receiver = trees.getElement(path).asType();
                        }
                        call(tree, ((MemberSelectTree) select).getIdentifier().toString(), element, receiver, path, false, parent, tree.getArguments());
                    }
                }
                return super.visitMethodInvocation(tree, unused);
            }

            @Override
            public Void visitNewClass(NewClassTree tree, Void unused) {
                Tree named = tree.getIdentifier();
                while (named instanceof ParameterizedTypeTree || named instanceof AnnotatedTypeTree) {
                    named = named instanceof ParameterizedTypeTree
                        ? ((ParameterizedTypeTree) named).getType()
                        : ((AnnotatedTypeTree) named).getUnderlyingType();
                }
                String name = named instanceof IdentifierTree ? ((IdentifierTree) named).getName().toString()
                    : named instanceof MemberSelectTree ? ((MemberSelectTree) named).getIdentifier().toString()
                    : null;
                if (name != null && written(getCurrentPath().getCompilationUnit(), tree)) {
                    if (tree.getClassBody() != null) {
                        // A class without a name: which constructor of the
                        // class it extends runs is not asked.
                        open(name);
                    } else {
                        call(tree, name, trees.getElement(getCurrentPath()), null, null, false, true, tree.getArguments());
                    }
                }
                return super.visitNewClass(tree, unused);
            }

            // A method named and not called: this::handle, Orders::save.
            @Override
            public Void visitMemberReference(MemberReferenceTree tree, Void unused) {
                CompilationUnitTree unit = getCurrentPath().getCompilationUnit();
                Element element = trees.getElement(getCurrentPath());
                Place place = element instanceof ExecutableElement ? declared.get(element) : null;
                TypeElement holder = element instanceof ExecutableElement ? owner(element) : null;
                if (place != null && holder != null && written(unit, tree) && !inDoubtfulClass()
                    && !doubtfulWithin(new TreePath(getCurrentPath(), tree.getQualifierExpression()))
                    && !doubtful(trees.getTypeMirror(new TreePath(getCurrentPath(), tree.getQualifierExpression())))
                    && !doubtful(trees.getTypeMirror(getCurrentPath()))
                    && !rivals(holder).contains(element.getSimpleName().toString())) {
                    add(unit, tree, place, "value", 0);
                }
                return super.visitMemberReference(tree, unused);
            }

            void open(String name) {
                if (!callers.isEmpty()) {
                    callers.peek().open.add(name);
                }
            }

            void add(CompilationUnitTree unit, Tree at, Place callee, String kind, int candidates) {
                int line = line(unit, at);
                int caller = callers.isEmpty() ? 0 : callers.peek().line;
                String edge = "{\"file\":" + quote(source.path) + ",\"line\":" + line + ",\"caller_line\":" + caller
                    + ",\"callee_file\":" + quote(callee.file) + ",\"callee_line\":" + callee.line
                    + ",\"kind\":" + quote(kind) + ",\"candidates\":" + candidates + "}";
                edges.put(Arrays.asList(source.path, line, caller, callee.file, callee.line, kind, candidates), edge);
            }

            // Whether a class the place being read is written in descends
            // from a type that is not known: a name used there without
            // saying on what may be one it inherits.
            boolean inDoubtfulClass() {
                for (TreePath path = getCurrentPath(); path != null; path = path.getParentPath()) {
                    if (path.getLeaf() instanceof ClassTree) {
                        Element element = trees.getElement(path);
                        if (element == null || doubtful(element.asType())) {
                            return true;
                        }
                    }
                }
                return false;
            }

            // Whether something written in an expression is of a type
            // that is not known. The type the compiler gives the whole of
            // it may then be a guess that does not show: the method a
            // lambda fits, what a call inside it gives back.
            boolean doubtfulWithin(TreePath expression) {
                boolean[] found = {false};
                new TreePathScanner<Void, Void>() {
                    @Override
                    public Void scan(Tree tree, Void unused) {
                        if (found[0] || tree == null) {
                            return null;
                        }
                        if (tree instanceof ExpressionTree) {
                            TypeMirror type = trees.getTypeMirror(new TreePath(getCurrentPath(), tree));
                            if (type != null && doubtful(type)) {
                                found[0] = true;
                                return null;
                            }
                        }
                        return super.scan(tree, unused);
                    }
                }.scan(expression, null);
                return found[0];
            }

            // Whether a class the place being read is written in has, or
            // inherits, what `declaring` declares: a name used without
            // saying on what is then one of its own, which no import hides.
            boolean ownMember(TypeElement declaring) {
                for (TreePath path = getCurrentPath(); path != null; path = path.getParentPath()) {
                    if (path.getLeaf() instanceof ClassTree) {
                        Element element = trees.getElement(path);
                        if (element instanceof TypeElement && ancestors((TypeElement) element).contains(declaring)) {
                            return true;
                        }
                    }
                }
                return false;
            }

            // Whether a method of the name called, of one of the classes
            // the place being read is written in, takes something of a type
            // that is not known.
            boolean rivalAround(String name) {
                for (TreePath path = getCurrentPath(); path != null; path = path.getParentPath()) {
                    if (path.getLeaf() instanceof ClassTree) {
                        Element element = trees.getElement(path);
                        if (element instanceof TypeElement && rivals((TypeElement) element).contains(name)) {
                            return true;
                        }
                    }
                }
                return false;
            }

            // The class the place being read is written in that has the
            // method called without saying on what.
            TypeElement implicitReceiver(TypeElement declaring) {
                for (TreePath path = getCurrentPath(); path != null; path = path.getParentPath()) {
                    if (path.getLeaf() instanceof ClassTree) {
                        Element element = trees.getElement(path);
                        if (element instanceof TypeElement && ancestors((TypeElement) element).contains(declaring)) {
                            return (TypeElement) element;
                        }
                    }
                }
                return declaring;
            }

            // Links one call. `receiver` is the type of what the method is
            // called on and `on` where that is written, both null when the
            // call does not say (`implicit`) and for a constructor; `fixed` when no other method can run in
            // place of the one the compiler names. What the compiler does
            // not settle leaves the name open: the links read from the
            // syntax for it stay.
            void call(Tree tree, String name, Element element, TypeMirror receiver, TreePath on, boolean implicit,
                boolean fixed, List<? extends ExpressionTree> arguments) {
                CompilationUnitTree unit = getCurrentPath().getCompilationUnit();
                TypeElement declaring = element instanceof ExecutableElement ? owner(element) : null;
                if (declaring == null || element.asType().getKind() != TypeKind.EXECUTABLE) {
                    open(name);
                    return;
                }
                ExecutableElement method = (ExecutableElement) element;
                boolean constructor = method.getKind() == ElementKind.CONSTRUCTOR;
                boolean doubt;
                // The name the methods that could be meant go by.
                String simple = method.getSimpleName().toString();
                if (implicit) {
                    URI file = unit.getSourceFile().toUri();
                    Set<String> names = hidden.get(file);
                    doubt = inDoubtfulClass() || (names != null && names.contains(name))
                        || (starred.contains(file) && !ownMember(declaring))
                        || rivalAround(simple) || rivals(declaring).contains(simple);
                } else {
                    doubt = doubtful(constructor ? declaring.asType() : receiver)
                        || (on != null && doubtfulWithin(on));
                    TypeElement type = constructor ? declaring : element(types.erasure(receiver));
                    doubt = doubt || rivals(type == null ? declaring : type).contains(simple)
                        || rivals(declaring).contains(simple);
                }
                doubt = doubt || doubtfulParameters(method);
                for (ExpressionTree argument : arguments) {
                    TreePath path = new TreePath(getCurrentPath(), argument);
                    doubt = doubt || doubtful(trees.getTypeMirror(path)) || doubtfulWithin(path);
                }
                if (doubt) {
                    open(name);
                    return;
                }
                Place place = declared.get(method);
                if (place != null) {
                    add(unit, tree, place, "static", 0);
                } else if (classes.contains(declaring)) {
                    // Of the project, and not written where a line tells it
                    // apart: a constructor nobody wrote, what a record or an
                    // enum is given, a file that is not read.
                    open(name);
                    return;
                }
                Set<Modifier> modifiers = method.getModifiers();
                if (constructor || fixed || method.getKind() != ElementKind.METHOD
                    || modifiers.contains(Modifier.STATIC) || modifiers.contains(Modifier.PRIVATE)
                    || modifiers.contains(Modifier.FINAL) || declaring.getModifiers().contains(Modifier.FINAL)) {
                    return;
                }
                TypeElement target = implicit ? implicitReceiver(declaring) : element(types.erasure(receiver));
                if (target == null) {
                    return;
                }
                List<Place> overriders = overriders(method, target);
                if (incomplete.contains(name) || unsure.contains(Arrays.asList(method, target))) {
                    open(name);
                }
                for (Place overrider : overriders) {
                    add(unit, tree, overrider, "dispatch", overriders.size());
                }
            }
        }
    }
}
