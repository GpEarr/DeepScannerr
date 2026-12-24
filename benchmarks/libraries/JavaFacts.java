import java.io.*;
import java.nio.file.*;
import java.util.*;
import java.util.stream.*;
import java.util.zip.*;
import org.objectweb.asm.*;

/** JavaFacts <jars dir> <out.tsv>: reads the bytecode of all the jars, without running it, and follows the calls back
 *  from what opens a connection or a process. Prints, for each public method: jar, class, method, static, distance
 *  (-1 when nothing was reached), signature evidence. */
public class JavaFacts {
    static final Set<String> SEED = new HashSet<>(List.of("java/net/Socket.<init>", "java/net/Socket.connect", "java/net/Socket.getOutputStream", "java/net/Socket.getInputStream", "java/net/URL.openStream", "java/net/URL.openConnection", "java/net/URLConnection.connect", "java/net/URLConnection.getInputStream", "java/net/HttpURLConnection.connect", "java/net/HttpURLConnection.getInputStream", "java/net/HttpURLConnection.getResponseCode", "java/net/DatagramSocket.send", "java/net/DatagramSocket.receive", "java/net/MulticastSocket.joinGroup", "java/net/ServerSocket.accept", "java/lang/ProcessBuilder.start", "java/lang/Runtime.exec", "java/sql/DriverManager.getConnection", "java/net/InetAddress.getByName", "java/net/InetAddress.getAllByName"));
    static final String[] SEED_OWNER = {"java/net/http/HttpClient", "java/net/http/WebSocket", "java/nio/channels/SocketChannel", "java/nio/channels/AsynchronousSocketChannel", "java/nio/channels/DatagramChannel", "javax/net/SocketFactory", "javax/net/ssl/SSLSocketFactory", "java/rmi/Naming", "java/rmi/registry/", "javax/naming/Context", "javax/naming/InitialContext", "javax/naming/directory/", "javax/naming/ldap/", "java/sql/Connection", "java/sql/Statement", "java/sql/PreparedStatement", "java/sql/CallableStatement", "java/sql/Driver", "javax/sql/DataSource", "javax/sql/ConnectionPoolDataSource", "javax/jms/", "jakarta/jms/", "javax/mail/", "jakarta/mail/", "javax/ws/rs/client/", "jakarta/ws/rs/client/", "javax/persistence/EntityManager", "jakarta/persistence/EntityManager", "javax/persistence/Query", "jakarta/persistence/Query", "javax/management/remote/"};
    /** Names many unrelated types have: a call to one says nothing of who answers, when many do. */
    static final Set<String> GENERIC = new HashSet<>(List.of("run", "call", "apply", "accept", "get", "test", "close", "toString", "hashCode", "equals", "compareTo", "compare", "next", "hasNext", "iterator", "execute", "submit", "addListener", "onNext", "onComplete", "onError", "onSubscribe", "request", "cancel", "read", "write", "flush", "size", "clone", "finalize", "invoke", "build", "create", "init", "start", "stop", "shutdown", "handle", "process", "log", "getName", "getValue", "getKey", "name", "value", "add", "remove", "put", "contains", "isEmpty", "newInstance", "initialize", "visit", "validate", "convert", "encode", "decode", "serialize", "deserialize", "transform", "forEach", "isDone", "await", "set", "reset", "clear", "copy", "of", "from", "getInstance", "newThread", "completed", "failed", "onFailure", "onSuccess", "operationComplete", "publish", "error", "warn", "info", "debug", "trace"));
    static final String[] IGNORED = {"org/slf4j", "org/apache/log4j", "org/apache/logging", "java/util/logging", "org/apache/commons/logging", "ch/qos/logback", "org/jboss/logging"};
    static final String[] ASYNC = {"Future;", "CompletionStage;", "Publisher;", "Mono;", "Flux;", "Uni;", "Multi;", "Single;", "Maybe;", "Completable;", "Observable;", "Flowable;"};
    static final String[] THROWN = {"IOException", "SQLException", "JMSException", "MessagingException", "NamingException", "RemoteException", "KeeperException", "MqttException", "SOAPException", "TimeoutException"};

    static final class M { String owner, name, desc; int access, jar; boolean sig; int[] calls; int depth = -1; }
    static final class C { String name, sup; String[] itf; int access, jar; Map<String, M> methods = new HashMap<>(); }
    static final Map<String, C> classes = new HashMap<>(400000);
    static final Map<String, Integer> refs = new HashMap<>(3000000);
    static final List<String> names = new ArrayList<>();
    static int ref(String s) { Integer i = refs.get(s); if (i == null) { i = names.size(); refs.put(s, i); names.add(s); } return i; }
    static boolean starts(String s, String[] p) { for (String x : p) if (s.startsWith(x)) return true; return false; }

    static void read(byte[] b, int jar) {
        ClassReader r; try { r = new ClassReader(b); } catch (RuntimeException e) { return; }
        C c = new C(); c.name = r.getClassName(); c.sup = r.getSuperName(); c.itf = r.getInterfaces(); c.access = r.getAccess(); c.jar = jar;
        if (classes.containsKey(c.name)) return;
        List<int[]> inner = new ArrayList<>();
        r.accept(new ClassVisitor(Opcodes.ASM9) {
            @Override public void visitInnerClass(String n, String o, String i, int a) { if (n.equals(c.name)) c.access = (c.access & ~7) | (a & 7) | (i == null ? Opcodes.ACC_SYNTHETIC : 0); }
            @Override public MethodVisitor visitMethod(int a, String n, String d, String s, String[] ex) {
                M m = new M(); m.owner = c.name; m.name = n; m.desc = d; m.access = a; m.jar = jar;
                String ret = d.substring(d.indexOf(')') + 1);
                for (String x : ASYNC) if (ret.endsWith(x)) m.sig = true;
                if (ex != null) for (String e : ex) for (String x : THROWN) if (e.endsWith(x)) m.sig = true;
                if (d.contains("kotlin/coroutines/Continuation;)")) m.sig = true;
                c.methods.put(n + d, m);
                LinkedHashSet<Integer> calls = new LinkedHashSet<>();
                return new MethodVisitor(Opcodes.ASM9) {
                    void add(String o, String n, String d) { if (o.charAt(0) != '[' && !starts(o, IGNORED)) calls.add(ref(o + "." + n + d)); }
                    @Override public void visitMethodInsn(int op, String o, String n, String d, boolean i) { add(o, n, d); }
                    @Override public void visitInvokeDynamicInsn(String n, String d, Handle h, Object... args) { for (Object x : args) if (x instanceof Handle k && k.getTag() >= 5) add(k.getOwner(), k.getName(), k.getDesc()); }
                    @Override public void visitEnd() { m.calls = calls.stream().mapToInt(Integer::intValue).toArray(); }
                };
            }
        }, ClassReader.SKIP_DEBUG | ClassReader.SKIP_FRAMES);
        classes.put(c.name, c);
    }

    public static void main(String[] a) throws IOException {
        List<Path> jars; try (var s = Files.list(Path.of(a[0]))) { jars = s.filter(p -> p.toString().endsWith(".jar")).sorted().toList(); }
        for (int j = 0; j < jars.size(); j++)
            try (ZipFile z = new ZipFile(jars.get(j).toFile())) {
                for (var e : Collections.list(z.entries()))
                    if (e.getName().endsWith(".class") && !e.getName().startsWith("META-INF/") && e.getSize() < (4 << 20)) try (InputStream i = z.getInputStream(e)) { read(i.readAllBytes(), j); }
            } catch (ZipException e) { System.err.println(jars.get(j) + ": " + e.getMessage()); }
        System.err.println(classes.size() + " classes, " + names.size() + " references");
        Map<String, List<String>> subs = new HashMap<>();
        for (C c : classes.values()) { if (c.sup != null) subs.computeIfAbsent(c.sup, k -> new ArrayList<>()).add(c.name); for (String i : c.itf) subs.computeIfAbsent(i, k -> new ArrayList<>()).add(c.name); }
        // Who calls each reference, and which references a definition answers.
        Map<Integer, List<M>> callers = new HashMap<>();
        for (C c : classes.values()) for (M m : c.methods.values()) if (m.calls != null) for (int r : m.calls) callers.computeIfAbsent(r, k -> new ArrayList<>()).add(m);
        Map<M, List<Integer>> answers = new HashMap<>();
        ArrayDeque<M> queue = new ArrayDeque<>();
        for (int r : callers.keySet()) {
            String s = names.get(r); int p = s.indexOf('('), q = s.lastIndexOf('.', p); String o = s.substring(0, q), n = s.substring(q + 1, p), key = s.substring(q + 1);
            if (SEED.contains(o + "." + n) || (starts(o, SEED_OWNER) && !n.startsWith("get") && !n.startsWith("set") && !n.startsWith("is") && !n.equals("<init>") && !n.equals("close"))) {
                for (M m : callers.get(r)) if (m.depth < 0) { m.depth = 1; queue.add(m); }
                continue;
            }
            C c = classes.get(o); if (c == null) continue;
            Set<String> seen = new HashSet<>();
            for (C k = c; k != null && seen.add(k.name); k = k.sup == null ? null : classes.get(k.sup)) { M m = k.methods.get(key); if (m != null) { answers.computeIfAbsent(m, x -> new ArrayList<>(1)).add(r); break; } }
            if (n.equals("<init>") || starts(o, new String[]{"java/", "javax/", "jakarta/", "kotlin/", "scala/", "reactor/core", "org/reactivestreams", "com/google/common", "com/fasterxml"})) continue;
            ArrayDeque<String> down = new ArrayDeque<>(subs.getOrDefault(o, List.of())); int count = 0; List<M> found = new ArrayList<>();
            while (!down.isEmpty() && count++ < 200) { String d = down.poll(); if (!seen.add(d)) continue; C k = classes.get(d); M m = k.methods.get(key); if (m != null) found.add(m); down.addAll(subs.getOrDefault(d, List.of())); }
            // Few answer it: one of them does what the caller asks. Many, with a name anything has: it says nothing.
            if (!GENERIC.contains(n) || found.size() <= 5) for (M m : found) answers.computeIfAbsent(m, x -> new ArrayList<>(1)).add(r);
        }
        while (!queue.isEmpty()) { M m = queue.poll(); for (int r : answers.getOrDefault(m, List.of())) for (M k : callers.get(r)) if (k.depth < 0) { k.depth = m.depth + 1; queue.add(k); } }
        // An abstract method communicates as the nearest of its implementations does.
        try (PrintWriter w = new PrintWriter(new BufferedWriter(new FileWriter(a[1])))) {
            for (C c : classes.values()) {
                if ((c.access & Opcodes.ACC_PUBLIC) == 0 || (c.access & Opcodes.ACC_SYNTHETIC) != 0) continue;
                for (M m : c.methods.values()) {
                    if ((m.access & Opcodes.ACC_PUBLIC) == 0 || (m.access & (Opcodes.ACC_SYNTHETIC | Opcodes.ACC_BRIDGE)) != 0 || m.name.equals("<clinit>")) continue;
                    int d = m.depth;
                    if ((m.access & Opcodes.ACC_ABSTRACT) != 0) { ArrayDeque<String> down = new ArrayDeque<>(subs.getOrDefault(c.name, List.of())); int n = 0; while (!down.isEmpty() && n++ < 200) { C k = classes.get(down.poll()); M x = k.methods.get(m.name + m.desc); if (x != null && x.depth >= 0 && (d < 0 || x.depth < d)) d = x.depth; down.addAll(subs.getOrDefault(k.name, List.of())); } }
                    w.println(jars.get(c.jar).getFileName() + "\t" + c.name + "\t" + m.name + "\t" + ((m.access & Opcodes.ACC_STATIC) != 0 ? 1 : 0) + "\t" + d + "\t" + (m.sig ? 1 : 0) + "\t" + m.desc.substring(m.desc.indexOf(')') + 1) + "\t" + (c.sup == null ? "" : c.sup) + "\t" + String.join(",", c.itf));
                }
            }
        }
    }
}
