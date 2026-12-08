# The Python helper of DeepScannerr.
#
# Run by python, as
#
#   python -I -S -B DeepScannerrPython.py check <mypy> <sources> <project.json>
#
# it asks mypy, used as a library, which function of the project each call
# of one Python project reaches, and prints the answer as JSON on standard
# output. It parses and checks types, and nothing else: no configuration
# file, no plugin, no cache, no worker, no other Python is read or started,
# and nothing of the project is imported or run.
#
# The first thing it does is to install an audit hook, which cannot be
# removed: the process stops at once if anything in it starts a program,
# opens a socket, loads a library through ctypes, opens a file for writing
# or changes the file system, opens a file outside its temporary directory,
# the directory of mypy and the installation of Python, or compiles or runs
# code read from the copies of the sources. It is a tripwire in the process
# itself, not a sandbox: it sees what Python reports to an audit hook, and
# what native code does without reporting it is not seen.
#
# It never reads the scanned directory. <sources> holds copies the scan
# made: `files.json` lists the path of every Python source copied, the copy
# of each being `tree/<path>`; `symbols.json` lists, in the same order, the
# functions the scan declared in each (`line`, `end_line`, `name`) with the
# names of the functions the scan linked each to from the syntax (`calls`).
# <project.json> names one project: its directory, its sources with the
# module name and the import root of each, and the import roots every file
# of the project can import from (`shared`). mypy is given the text of the
# sources and the stubs of the standard library its package holds: it may
# look for no other file, the copies included, so that a module is one of
# the project only under the name it is given here.
#
# The functions are named as the scan names them: by the line of their
# `def` and their name. A call is written in the innermost function whose
# lines hold its line. Lines are counted on line feeds only, as the scan
# counts them: a source with a carriage return that ends no line is left
# out, since mypy would count it as one.
#
# The answer:
#
#   files      how many sources of the project mypy was given
#   failed     those with a call the types do not settle
#   left_out   those mypy is not given: a syntax it does not read, a
#              carriage return that ends no line, a relative import that
#              leaves every package, the name of a module of Python that
#              mypy needs its own stub for
#   edges      file, line, caller_line (0 outside any function),
#              callee_file, callee_line, kind, candidates, names: the
#              names the call is written with
#   functions  file, line, resolved, open: the names it calls that the
#              types do not settle. Only the functions mypy has in its
#              tree are listed: one in the part of a file that mypy drops
#              (after `assert sys.platform == ...`) or in a branch it
#              does not read (another platform, another version, the
#              `else` of `if TYPE_CHECKING`) keeps every link read from
#              the syntax. A name the scan linked and no call seen
#              here is written with (a call in an annotation) is open.
#
# The kinds: `static`, the function the call is bound to; `dispatch`, one
# of several the call may run (the methods of the classes of the project
# that override the one called, the methods of each member of a union),
# `candidates` telling how many; `value`, a function named and not called.

import sys
import os

if len(sys.argv) != 5 or sys.argv[1] != "check":
    sys.exit(2)

MYPY = os.path.realpath(sys.argv[2])
SOURCES = os.path.realpath(sys.argv[3])
TEMP = os.path.dirname(SOURCES)
TREE = os.path.join(SOURCES, "tree")
INSTALLATION = os.path.realpath(sys.base_prefix)
READABLE = (TEMP, MYPY, INSTALLATION)

# ------------------------------------------------------------- the tripwire

STOPPED = (
    "subprocess.",
    "_posixsubprocess.",
    "os.system",
    "os.exec",
    "os.posix_spawn",
    "os.spawn",
    "os.fork",
    "os.forkpty",
    "os.startfile",
    "os.kill",
    "os.killpg",
    "pty.",
    "socket.",
    "ctypes.",
    "_ctypes.",
    "_winapi.",
    "winreg.",
    "webbrowser.",
    "urllib.",
    "http.",
    "ftplib.",
    "smtplib.",
    "poplib.",
    "imaplib.",
    "nntplib.",
    "telnetlib.",
    "sqlite3.",
    "os.remove",
    "os.rename",
    "os.rmdir",
    "os.mkdir",
    "os.chmod",
    "os.chown",
    "os.chflags",
    "os.lchflags",
    "os.link",
    "os.symlink",
    "os.truncate",
    "os.utime",
    "os.chdir",
    "os.setxattr",
    "os.removexattr",
    "shutil.",
    "tempfile.",
)
WRITING = os.O_WRONLY | os.O_RDWR | os.O_APPEND | os.O_CREAT | os.O_TRUNC
hooked = []


def within(path, directories):
    return any(path == directory or path.startswith(directory + os.sep) for directory in directories)


def real(path):
    if isinstance(path, bytes):
        path = os.fsdecode(path)
    return os.path.realpath(path)


def stop():
    os._exit(6)


def allowed(event, args):
    if event.startswith(STOPPED):
        return False
    if event == "open":
        path, mode, flags = args[0], args[1], args[2]
        if isinstance(path, int):
            return True
        if isinstance(mode, str) and any(letter in mode for letter in "wax+"):
            return False
        if isinstance(flags, int) and flags & WRITING:
            return False
        return within(real(path), READABLE)
    if event == "import":
        filename = args[1]
        if filename is None:
            return True
        found = real(filename)
        return within(found, (MYPY, INSTALLATION)) and not within(found, (TEMP,))
    if event == "compile":
        filename = args[1]
        if isinstance(filename, (str, bytes)):
            name = os.fsdecode(filename) if isinstance(filename, bytes) else filename
            if os.path.isabs(name):
                found = real(name)
                return within(found, (MYPY, INSTALLATION)) and not within(found, (TEMP,))
        return True
    if event == "exec":
        code = args[0]
        name = getattr(code, "co_filename", "")
        if isinstance(name, str) and os.path.isabs(name):
            found = real(name)
            return within(found, (MYPY, INSTALLATION)) and not within(found, (TEMP,))
        return True
    return True


def hook(event, args):
    if event == "deepscannerr.hook":
        hooked.append(True)
        return
    # What cannot be told is stopped too.
    try:
        if not allowed(event, args):
            stop()
    except Exception:
        stop()


sys.addaudithook(hook)
sys.audit("deepscannerr.hook")
if not hooked:
    sys.exit(5)

# Not every Python reports a process started without `subprocess`.
try:
    import _posixsubprocess

    _posixsubprocess.fork_exec = lambda *args, **kwargs: stop()
except ImportError:
    pass

# ------------------------------------------------------------------- mypy

for name in list(os.environ):
    if name.upper().startswith(("MYPY", "PYTHON")):
        del os.environ[name]
sys.setrecursionlimit(1 << 14)
sys.path.append(MYPY)
# What mypy would use when it finds it, and does not need: a library that
# reads the system to count processors, the terminal, another JSON library.
for name in ("psutil", "_curses", "curses", "orjson"):
    sys.modules[name] = None

import io
import json

# Nothing but the answer reaches standard output, whatever mypy prints.
ANSWER = sys.stdout
sys.stdout = io.StringIO()

try:
    from mypy import build
    from mypy import nodes as N
    from mypy import types as T
    from mypy.errors import CompileError, Errors
    from mypy.fscache import FileSystemCache
    from mypy.modulefinder import BuildSource
    from mypy.options import Options
    from mypy.parse import parse
    from mypy.version import __version__ as MYPY_VERSION
    import mypy.nativeparse  # noqa: F401  the parser mypy 2 needs
except Exception:
    sys.exit(3)
if not str(MYPY_VERSION).startswith("2."):
    sys.exit(3)


def failed_here(*args):
    """An error of this helper, on something of mypy it did not expect."""
    os._exit(8)


sys.excepthook = failed_here

TYPESHED = os.path.join(MYPY, "mypy", "typeshed")


class Confined(FileSystemCache):
    """What mypy looks for on disk: its own stubs only. The sources are
    given to it as text, each under the name of its module."""

    def seen(self, path):
        return within(os.path.abspath(path), (TYPESHED,))

    def stat_or_none(self, path):
        if not self.seen(path):
            return None
        return super().stat_or_none(path)

    def listdir(self, path):
        if not self.seen(path):
            raise FileNotFoundError(path)
        return super().listdir(path)


def options():
    found = Options()
    found.incremental = False
    found.cache_dir = os.devnull
    found.sqlite_cache = False
    found.num_workers = 0
    found.config_file = None
    found.plugins = []
    found.mypy_path = []
    found.python_executable = None
    found.no_site_packages = True
    found.install_types = False
    found.ignore_missing_imports = True
    found.follow_imports = "skip"
    found.follow_untyped_imports = False
    found.check_untyped_defs = True
    found.preserve_asts = True
    found.export_types = True
    found.show_traceback = False
    found.raise_exceptions = False
    found.report_dirs = {}
    found.junit_xml = None
    found.always_true = []
    found.always_false = []
    # A name given values of other types keeps each of them, as a union.
    found.allow_redefinition = True
    return found


def read_json(path):
    with open(path, encoding="utf-8") as file:
        return json.load(file)


files = read_json(os.path.join(SOURCES, "files.json"))
declared = read_json(os.path.join(SOURCES, "symbols.json"))
project = read_json(sys.argv[4])
SHARED = set(project["shared"])

members = []
for member in project["files"]:
    relative = files[member["position"]]
    members.append(
        {
            "file": relative,
            "position": member["position"],
            "module": member["module"],
            "root": member["root"],
        }
    )
ROOT_OF = {member["file"]: member["root"] for member in members}

# ------------------------------------------------------------------ build

left_out = set()
sources = []
for member in members:
    path = os.path.join(TREE, *member["file"].split("/"))
    try:
        with open(path, encoding="utf-8", newline="") as file:
            text = file.read()
    except (OSError, UnicodeDecodeError):
        left_out.add(member["file"])
        continue
    if "\r" in text.replace("\r\n", ""):
        left_out.add(member["file"])
        continue
    base = os.path.join(TREE, *member["root"].split("/")) if member["root"] else TREE
    sources.append((member, BuildSource(path, member["module"], text, base_dir=base)))

# The modules mypy must find in its own stubs: a source that takes the
# name of one stops it.
LIBRARY = {name.split(".")[0] for name in build.CORE_BUILTIN_MODULES}


def climbs(member, tree):
    """Whether a relative import of the file leaves every package: mypy
    stops on it."""
    parts = member["module"].split(".")
    package = member["file"].rsplit("/", 1)[-1].startswith("__init__.")
    for statement in tree.imports:
        if not isinstance(statement, (N.ImportFrom, N.ImportAll)) or not statement.relative:
            continue
        levels = statement.relative - (1 if package else 0)
        above = parts[:-levels] if levels > 0 else parts
        if not above and not statement.id:
            return True
    return False


# What mypy cannot be given is left out before anything else.
parsing = options()
kept = []
for member, source in sources:
    errors = Errors(parsing)
    try:
        tree = parse(source.text, source.path, source.module, errors, parsing, eager=True)
        blocked = (
            errors.is_blockers()
            or member["module"].split(".")[0] in LIBRARY
            or climbs(member, tree)
        )
    except Exception:
        blocked = True
    if blocked:
        left_out.add(member["file"])
    else:
        kept.append((member, source))
sources = kept

MAX_BUILDS = 32
result = None
for attempt in range(MAX_BUILDS):
    if not sources:
        break
    try:
        result = build.build(
            [source for _, source in sources],
            options(),
            fscache=Confined(),
            stdout=io.StringIO(),
            stderr=io.StringIO(),
        )
        break
    except CompileError as error:
        blocker = error.module_with_blocker
        found = [entry for entry in sources if entry[1].module == blocker]
        if not found:
            sys.exit(7)
        left_out.add(found[0][0]["file"])
        sources = [entry for entry in sources if entry[1].module != blocker]
else:
    sys.exit(7)

# ------------------------------------------------------------------- walk

CHILDREN = {
    "MypyFile": ("defs",),
    "Block": ("body",),
    "FuncDef": ("arguments", "body"),
    "LambdaExpr": ("arguments", "body"),
    "Argument": ("initializer",),
    "OverloadedFuncDef": ("items", "impl"),
    "ClassDef": ("decorators", "base_type_exprs", "metaclass", "keywords", "defs"),
    "Decorator": ("decorators", "func"),
    "ExpressionStmt": ("expr",),
    "AssignmentStmt": ("rvalue", "lvalues"),
    "OperatorAssignmentStmt": ("rvalue", "lvalue"),
    "WhileStmt": ("expr", "body", "else_body"),
    "ForStmt": ("index", "expr", "body", "else_body"),
    "ReturnStmt": ("expr",),
    "AssertStmt": ("expr", "msg"),
    "DelStmt": ("expr",),
    "IfStmt": ("expr", "body", "else_body"),
    "RaiseStmt": ("expr", "from_expr"),
    "TryStmt": ("body", "types", "vars", "handlers", "else_body", "finally_body"),
    "WithStmt": ("expr", "target", "body"),
    "MatchStmt": ("subject", "patterns", "guards", "bodies"),
    "TypeAliasStmt": ("value",),
    "MemberExpr": ("expr",),
    "YieldFromExpr": ("expr",),
    "YieldExpr": ("expr",),
    "CallExpr": ("callee", "args"),
    "OpExpr": ("left", "right"),
    "ComparisonExpr": ("operands",),
    "SliceExpr": ("begin_index", "end_index", "stride"),
    "CastExpr": ("expr",),
    "AssertTypeExpr": ("expr",),
    "RevealExpr": ("expr",),
    "AssignmentExpr": ("target", "value"),
    "UnaryExpr": ("expr",),
    "ListExpr": ("items",),
    "TupleExpr": ("items",),
    "SetExpr": ("items",),
    "DictExpr": ("items",),
    "TemplateStrExpr": ("items",),
    "IndexExpr": ("base", "index"),
    "GeneratorExpr": ("sequences", "indices", "condlists", "left_expr"),
    "DictionaryComprehension": ("sequences", "indices", "condlists", "key", "value"),
    "ListComprehension": ("generator",),
    "SetComprehension": ("generator",),
    "ConditionalExpr": ("cond", "if_expr", "else_expr"),
    "TypeApplication": ("expr",),
    "StarExpr": ("expr",),
    "AwaitExpr": ("expr",),
    "SuperExpr": ("call",),
    "AsPattern": ("pattern", "name"),
    "OrPattern": ("patterns",),
    "ValuePattern": ("expr",),
    "SequencePattern": ("patterns",),
    "StarredPattern": ("capture",),
    "MappingPattern": ("keys", "values", "rest"),
    "ClassPattern": ("class_ref", "positionals", "keyword_values"),
}


def gather(value, into):
    if isinstance(value, N.Node):
        into.append(value)
    elif isinstance(value, (list, tuple)):
        for item in value:
            gather(item, into)
    elif isinstance(value, dict):
        for item in value.values():
            gather(item, into)


def children(node):
    found = []
    for name in CHILDREN.get(type(node).__name__, ()):
        gather(getattr(node, name, None), found)
    return found


def walk(tree, visit):
    """Calls visit(node, function, unreachable) on every node, function
    being the innermost FuncDef the node is in."""
    stack = [(tree, None, False)]
    while stack:
        node, function, unreachable = stack.pop()
        if isinstance(node, N.Block) and node.is_unreachable:
            unreachable = True
        visit(node, function, unreachable)
        inner = node if isinstance(node, N.FuncDef) else function
        for child in reversed(children(node)):
            stack.append((child, inner, unreachable))


trees = []
for member, source in sources:
    tree = result.files.get(source.module)
    if tree is not None:
        trees.append((member["file"], tree))

# The names given a value of another type than their first one: mypy keeps
# the first type and reports an `assignment` error, and binds the later
# calls to that first type. Such a name is not settled by its type.
def retyping(wanted):
    def visit(node, function, unreachable):
        if isinstance(node, N.AssignmentStmt) and node.line in wanted:
            for lvalue in node.lvalues:
                if isinstance(lvalue, N.MemberExpr):
                    retyped_attributes.add(lvalue.name)
                elif isinstance(lvalue, N.NameExpr) and lvalue.node is not None:
                    retyped_vars.add(id(lvalue.node))

    return visit


retyped_attributes = set()
retyped_vars = set()
if result is not None:
    assigned = {}
    for path, infos in result.manager.errors.error_info_map.items():
        for info in infos:
            if info.code is not None and info.code.code == "assignment":
                assigned.setdefault(real(path), set()).add(info.line)
    for file, tree in trees:
        wanted = assigned.get(real(tree.path), set())
        if wanted:
            walk(tree, retyping(wanted))


def retyped(receiver):
    """Whether the receiver is an attribute or a name given a value of
    another type than its first one."""
    if isinstance(receiver, N.MemberExpr):
        return receiver.name in retyped_attributes
    if isinstance(receiver, N.RefExpr):
        return id(receiver.node) in retyped_vars
    return False

# The functions and classes of the project, by the node mypy has for them.
definitions = {}
classes = {}
variants = set()


def bound_by(statement):
    """The names an import binds, each with what it binds it to."""
    found = []
    if isinstance(statement, N.ImportFrom):
        for name, alias in statement.names:
            found.append((alias or name, ("from", statement.relative, statement.id, name)))
    elif isinstance(statement, N.Import):
        for name, alias in statement.ids:
            if alias:
                found.append((alias, ("as", name)))
            else:
                first = name.split(".")[0]
                found.append((first, ("import", first)))
    return found


def outer_names(block, into):
    """The names the statements of a block define or import: not those of
    the functions and classes in it."""
    for statement in block.body:
        if isinstance(statement, (N.FuncDef, N.Decorator, N.OverloadedFuncDef, N.ClassDef)):
            into.add(statement.name)
        elif isinstance(statement, (N.Import, N.ImportFrom)):
            into.update(name for name, _ in bound_by(statement))
        else:
            for child in children(statement):
                if isinstance(child, N.Block):
                    outer_names(child, into)


def base_name(expression):
    """The name a chain of members starts from: `a` of `a.b.c`."""
    while isinstance(expression, N.MemberExpr):
        expression = expression.expr
    return expression.name if isinstance(expression, N.NameExpr) else ""


def collect(file):
    # What each name an import of the file binds is bound to.
    imported = {}

    def visit(node, function, unreachable):
        if isinstance(node, (N.Import, N.ImportFrom)):
            for name, source in bound_by(node):
                imported.setdefault(name, set()).add(source)
        if unreachable:
            # mypy does not look at a branch for another platform, another
            # version or the run itself (`else` of `if TYPE_CHECKING`): what
            # is defined there is not read, and so keeps every link read
            # from the syntax.
            return
        if isinstance(node, (N.IfStmt, N.MatchStmt)):
            # A name defined or imported in such a branch: mypy binds it to
            # what the other branch gives, and either may run.
            for child in children(node):
                if isinstance(child, N.Block) and child.is_unreachable:
                    outer_names(child, variants)
        if isinstance(node, (N.MypyFile, N.Block)):
            # A name defined twice among the statements of one block: Python
            # runs the last definition, mypy binds the first.
            body = node.defs if isinstance(node, N.MypyFile) else node.body
            names = [s.name for s in body if isinstance(s, (N.FuncDef, N.Decorator, N.OverloadedFuncDef))]
            variants.update(n for n in names if names.count(n) > 1)
        if isinstance(node, N.FuncDef):
            definitions[id(node)] = (file, node.line, node.name)
            # A function defined again under the same name, in the
            # branches of an `if` or of a `try`: either may run.
            if getattr(node, "original_def", None) is not None:
                variants.add(node.name)
        elif isinstance(node, N.ClassDef) and node.info is not None:
            # Not a class mypy did not work out.
            if not isinstance(node.info, N.FakeInfo) and getattr(node.info, "mro", None):
                classes[id(node.info)] = (file, node.info)

    return visit, imported


for file, tree in trees:
    visit, imported = collect(file)
    walk(tree, visit)
    # A name imported from two places (`try: from fast import f` /
    # `except ImportError: from slow import f`): mypy binds the first,
    # and either may be the one that runs.
    variants.update(name for name, places in imported.items() if len(places) > 1)

# The names of the classes and functions defined more than once under the
# same name: mypy binds the first definition and keeps the others as
# `name-redefinition`, while Python runs the last one.
redefined = set()
for table in [tree.names for _, tree in trees] + [info.names for _, info in classes.values()]:
    for key in table:
        if "-redefinition" in key:
            redefined.add(key.split("-redefinition")[0])


def unsure(info):
    """Whether a class of the project in the mro of info is defined more
    than once, so that mypy's class is not the one Python runs."""
    return any(one.name in redefined for one in info.mro if id(one) in classes)


descendants = {}
for _, info in classes.values():
    for base in info.mro[1:]:
        descendants.setdefault(id(base), []).append(info)

# The functions of the scan, by file.
scan_functions = {}
for position, relative in enumerate(files):
    listed = declared[position] if position < len(declared) else []
    by_place = {}
    lines = {}
    for one in listed:
        by_place[(one["line"], one["name"])] = one
        lines[one["line"]] = lines.get(one["line"], 0) + 1
    shared_lines = {line for line, times in lines.items() if times > 1}
    scan_functions[relative] = (listed, by_place, shared_lines)


def enclosing(file, line):
    listed, _, _ = scan_functions.get(file, ([], {}, set()))
    found = None
    for one in listed:
        if one["line"] <= line <= one["end_line"]:
            if found is None or one["end_line"] - one["line"] < found["end_line"] - found["line"]:
                found = one
    return found


def scan_function(file, line, name):
    return scan_functions.get(file, ([], {}, set()))[1].get((line, name))


def is_shared(file, one):
    return one is not None and one["line"] in scan_functions.get(file, ([], {}, set()))[2]


# ---------------------------------------------------------------- targets

LOST = "lost"
OPEN = "open"


def target_of(node):
    """The function of the scan a definition of mypy is: a dict with file
    and line; None when it is not one of the project; LOST when it is one
    of the project that the scan does not name; OPEN when what it is
    depends on more than its declaration."""
    if isinstance(node, N.Decorator):
        if node.var.is_property:
            return OPEN
        return target_of(node.func)
    if isinstance(node, N.OverloadedFuncDef):
        if node.is_property:
            return OPEN
        if node.impl is not None:
            return target_of(node.impl)
        project = any(
            id(item.func if isinstance(item, N.Decorator) else item) in definitions
            for item in node.items
        )
        return LOST if project else None
    if isinstance(node, N.FuncDef):
        place = definitions.get(id(node))
        if place is None:
            return None
        if node.name in variants:
            return OPEN
        file, line, name = place
        if scan_function(file, line, name) is None:
            return LOST
        return {"file": file, "line": line, "name": name}
    return None


def lookup(info, name, after=None):
    """The class of the mro of info that declares name, and what it declares."""
    mro = info.mro
    if after is not None:
        positions = [index for index, one in enumerate(mro) if one is after]
        mro = mro[positions[0] + 1 :] if positions else []
    for one in mro:
        if name in one.names:
            return one, one.names[name].node
    return None, None


def loose(info):
    return any(one.fallback_to_any for one in info.mro)


def hidden(info, owner):
    """Whether a class of the mro of info before owner is unknown, so that
    a name found in owner may be shadowed by it."""
    for one in info.mro:
        if one is owner:
            return False
        if one.fallback_to_any:
            return True
    return False


def overriders(info, name):
    """What each class of the project derived from info reaches for name:
    the targets of the scan, and the other declarations (not one of the
    scan, not a function) as they are; a derived class that inherits the
    name from a sibling base reaches that one."""
    found = []
    for heir in descendants.get(id(info), ()):
        owner, node = lookup(heir, name)
        if node is None:
            continue
        target = target_of(node)
        if target not in found:
            found.append(target)
    return found


def visible(caller_file, target):
    root = ROOT_OF.get(target["file"])
    return root in SHARED or root == ROOT_OF.get(caller_file)


def receivers(type_):
    """The classes a value of this type may be, or None when the type does
    not tell (Any)."""
    proper = T.get_proper_type(type_)
    if isinstance(proper, T.AnyType):
        return None
    if isinstance(proper, T.Instance):
        return [proper.type]
    if isinstance(proper, T.TypeType):
        return receivers(proper.item)
    if isinstance(proper, (T.CallableType, T.Overloaded)) and proper.is_type_obj():
        return [proper.type_object()]
    if isinstance(proper, T.TypeVarType):
        return receivers(proper.upper_bound)
    if isinstance(proper, T.UnionType):
        found = []
        for item in proper.items:
            some = receivers(item)
            if some is None:
                return None
            for one in some:
                if all(known is not one for known in found):
                    found.append(one)
        return found
    if isinstance(proper, T.TupleType):
        return receivers(proper.partial_fallback)
    if isinstance(proper, (T.TypedDictType, T.LiteralType)):
        return receivers(proper.fallback)
    return []


# ---------------------------------------------------------------- answers

edges = []
opened = {}
noted = {}
failed = set()
types = result.types if result is not None else {}
class_names = {info.name for _, info in classes.values()}
FUNCTIONS = (N.FuncDef, N.Decorator, N.OverloadedFuncDef)


def open_names(file, caller, names):
    if caller is None or is_shared(file, caller):
        return
    known = opened.setdefault((file, caller["line"]), set())
    for name in names:
        if isinstance(name, str) and name:
            known.add(name)


def edge(file, line, caller, target, kind, candidates, names):
    edges.append(
        {
            "file": file,
            "line": line,
            "caller_line": caller["line"] if caller is not None else 0,
            "callee_file": target["file"],
            "callee_line": target["line"],
            "kind": kind,
            "candidates": candidates,
            "names": sorted(set(name for name in names if isinstance(name, str) and name)),
        }
    )


def aliases_of(tree):
    """The names an import binds under another name, by that name."""
    found = {}
    for statement in getattr(tree, "imports", ()):
        if isinstance(statement, N.ImportFrom):
            for name, alias in statement.names:
                if alias is not None and alias != name:
                    found.setdefault(alias, set()).add(name)
    return found


def written_in(file, node, function):
    """The function of the scan a node is written in, and whether its line
    tells it: not when the function the line names is not the one the node
    is in, or shares its line with another."""
    by_line = enclosing(file, node.line)
    really = None
    if function is not None:
        place = definitions.get(id(function))
        if place is not None:
            really = scan_function(*place)
        if really is None:
            return by_line, False
    if really is not by_line or is_shared(file, by_line):
        return by_line, False
    return by_line, True


class Site:
    """One call: where it is written, and with what names."""

    def __init__(self, file, node, function, aliases):
        self.file = file
        self.line = node.line
        self.caller, self.told = written_in(file, node, function)
        callee = node.callee
        self.written = callee.name if isinstance(callee, (N.RefExpr, N.SuperExpr)) else ""
        self.names = [self.written]
        if isinstance(callee, N.NameExpr):
            self.names += sorted(aliases.get(self.written, ()))
        # The names the scan may have linked this call by.
        if self.caller is not None and self.written:
            known = noted.setdefault((file, self.caller["line"]), set())
            known.update(self.names)
            if self.builds(callee):
                known.add("__init__")

    def builds(self, callee):
        """Whether the call may be the one of a class."""
        if self.written[:1].isupper() or self.written in class_names:
            return True
        if isinstance(callee, N.RefExpr) and isinstance(callee.node, (N.TypeInfo, N.TypeAlias)):
            return True
        found = types.get(callee)
        proper = T.get_proper_type(found) if found is not None else None
        if isinstance(proper, T.TypeType):
            return True
        return isinstance(proper, (T.CallableType, T.Overloaded)) and proper.is_type_obj()

    def unsettled(self, failing):
        """The call keeps the links read from the syntax; `failing` when
        the types do not tell what it reaches."""
        extra = []
        if self.written[:1].isupper() or self.written in class_names:
            extra.append("__init__")
        open_names(self.file, self.caller, self.names + extra)
        if failing:
            failed.add(self.file)

    def bind(self, target, kind, candidates):
        if not visible(self.file, target):
            return False
        edge(self.file, self.line, self.caller, target, kind, candidates, self.names)
        return True


def settle(site, target, info):
    """A call bound to one declaration: `info` is the class it was looked
    up in, if any."""
    if target in (LOST, OPEN):
        site.unsettled(False)
    elif isinstance(target, dict):
        if not site.bind(target, "static", 0):
            site.unsettled(True)
    elif info is not None and loose(info):
        site.unsettled(True)


def construct(site, info, heirs):
    """`C()`: the `__init__` it runs; with `heirs`, a class known by its
    type only, also those of the classes of the project derived from it."""
    if unsure(info):
        site.unsettled(False)
        return
    owner, init = lookup(info, "__init__")
    if init is None or owner is None:
        return
    if hidden(info, owner):
        site.unsettled(True)
        return
    if id(owner) not in classes:
        if loose(info):
            site.unsettled(True)
        return
    target = target_of(init)
    if not isinstance(target, dict):
        settle(site, target, info)
        return
    found = [target]
    if heirs:
        for heir in descendants.get(id(info), ()):
            owner, node = lookup(heir, "__init__")
            if node is None:
                continue
            other = target_of(node)
            if not isinstance(other, dict):
                site.unsettled(False)
                return
            if other not in found:
                found.append(other)
    if not site.bind(target, "static", 0):
        site.unsettled(True)
        return
    for other in found[1:]:
        site.bind(other, "dispatch", len(found))


def method(site, callee):
    """`x.m()`: the method the type of x binds, and with no class named,
    those of the classes of the project that override it."""
    receiver = callee.expr
    if isinstance(receiver, N.RefExpr) and isinstance(receiver.node, N.MypyFile):
        site.unsettled(True)
        return
    if retyped(receiver):
        site.unsettled(False)
        return
    receiver_type = types.get(receiver)
    if receiver_type is None:
        site.unsettled(False)
        return
    infos = receivers(receiver_type)
    if infos is None:
        site.unsettled(True)
        return
    exact = isinstance(receiver, N.RefExpr) and isinstance(receiver.node, N.TypeInfo)
    statics = []
    heirs = []
    for info in infos:
        if unsure(info):
            site.unsettled(False)
            return
        owner, found = lookup(info, callee.name)
        if found is None:
            site.unsettled(True)
            return
        if hidden(info, owner):
            site.unsettled(True)
            return
        if owner.is_protocol or info.is_protocol:
            site.unsettled(False)
            return
        target = target_of(found)
        if target in (LOST, OPEN) or (target is None and not isinstance(found, FUNCTIONS)):
            site.unsettled(False)
            return
        if isinstance(target, dict):
            if not visible(site.file, target):
                site.unsettled(True)
                return
            if target not in statics:
                statics.append(target)
        elif loose(info):
            site.unsettled(True)
            return
        if not exact:
            for other in overriders(info, callee.name):
                if not isinstance(other, dict):
                    site.unsettled(False)
                    return
                if other not in statics and other not in heirs:
                    heirs.append(other)
    every = statics + [other for other in heirs if other not in statics]
    if len(infos) == 1:
        for target in statics:
            site.bind(target, "static", 0)
        for other in heirs:
            site.bind(other, "dispatch", len(every))
    else:
        for target in every:
            site.bind(target, "dispatch", len(every))


def call(site, node, unreachable):
    callee = node.callee
    if not isinstance(callee, (N.RefExpr, N.SuperExpr)):
        # What is called is worked out where the call is: the scan names
        # no function for it either.
        return
    if isinstance(callee, N.NameExpr) and callee.name == "super" and callee.node is None:
        return
    if not site.told or unreachable:
        site.unsettled(False)
        return
    if site.written in variants or base_name(callee) in variants:
        site.unsettled(False)
        return
    if site.written in redefined:
        site.unsettled(False)
        return
    callee_type = types.get(node if isinstance(callee, N.SuperExpr) else callee)
    if callee_type is None:
        # Code the checker did not reach.
        site.unsettled(False)
        return
    if isinstance(T.get_proper_type(callee_type), T.AnyType):
        site.unsettled(True)
        return
    if isinstance(callee, N.SuperExpr):
        info = callee.info
        if info is None:
            site.unsettled(True)
            return
        owner, found = lookup(info, callee.name, after=info)
        if found is None:
            site.unsettled(loose(info))
            return
        if hidden(info, owner):
            site.unsettled(True)
            return
        # The instance may be of a class derived from info, whose mro
        # gives the super() call another method: each must reach the same.
        for heir in descendants.get(id(info), ()):
            if lookup(heir, callee.name, after=info)[1] is not found:
                site.unsettled(False)
                return
        settle(site, target_of(found), info)
        return
    found = callee.node
    if isinstance(found, FUNCTIONS):
        settle(site, target_of(found), None)
        return
    if isinstance(found, N.TypeInfo):
        construct(site, found, False)
        return
    if isinstance(found, N.TypeAlias):
        # Another name of one class: no other class is built by it.
        named = T.get_proper_type(found.target)
        if isinstance(named, T.Instance):
            construct(site, named.type, False)
        else:
            site.unsettled(False)
        return
    if isinstance(callee, N.MemberExpr) and found is None:
        method(site, callee)
        return
    # A class known by its type only (`cls()`, `k()` with `k: type[C]`):
    # the classes of the project derived from it may be built too.
    proper = T.get_proper_type(callee_type)
    built = None
    if isinstance(proper, T.TypeType):
        built = receivers(proper.item)
        if built is None:
            site.unsettled(True)
            return
    elif isinstance(proper, (T.CallableType, T.Overloaded)) and proper.is_type_obj():
        built = [proper.type_object()]
    if built is not None:
        for info in built:
            construct(site, info, True)
        return
    # A variable, a parameter or an attribute that holds a function: what
    # it calls is known by its type only.
    site.unsettled(False)


def value(file, node, function, unreachable):
    """A function named and not called: passed, stored, returned."""
    if unreachable:
        return
    caller, told = written_in(file, node, function)
    if not told:
        return
    found = node.node
    targets = []
    if node.name in variants or base_name(node) in variants:
        return
    if isinstance(found, FUNCTIONS):
        target = target_of(found)
        if isinstance(target, dict):
            targets.append(target)
    elif isinstance(node, N.MemberExpr) and found is None and types.get(node) is not None:
        receiver = node.expr
        if isinstance(receiver, N.RefExpr) and isinstance(receiver.node, N.MypyFile):
            return
        if retyped(receiver):
            return
        receiver_type = types.get(receiver)
        infos = receivers(receiver_type) if receiver_type is not None else None
        if not infos:
            return
        exact = isinstance(receiver, N.RefExpr) and isinstance(receiver.node, N.TypeInfo)
        for info in infos:
            if unsure(info):
                return
            owner, declared_node = lookup(info, node.name)
            if declared_node is None or owner.is_protocol or not isinstance(declared_node, FUNCTIONS):
                return
            target = target_of(declared_node)
            if not isinstance(target, dict):
                return
            if target not in targets:
                targets.append(target)
            if not exact:
                for other in overriders(info, node.name):
                    if not isinstance(other, dict):
                        return
                    if other not in targets:
                        targets.append(other)
    for target in targets:
        if visible(file, target):
            edge(file, node.line, caller, target, "value", len(targets), [])


def check(file, tree):
    aliases = aliases_of(tree)
    # The names a call is made through, and the objects a member is read
    # from: neither is a function named as a value.
    not_values = set()

    def visit(node, function, unreachable):
        if isinstance(node, N.CallExpr):
            not_values.add(id(node.callee))
            call(Site(file, node, function, aliases), node, unreachable)
        if isinstance(node, N.MemberExpr):
            not_values.add(id(node.expr))
        if isinstance(node, (N.NameExpr, N.MemberExpr)) and id(node) not in not_values:
            value(file, node, function, unreachable)

    walk(tree, visit)

for file, tree in trees:
    check(file, tree)

# Only what mypy has in its tree is settled: it drops what follows an
# `assert` on the platform or the version that cannot hold.
in_tree = set(definitions.values())
functions = []
for file, tree in trees:
    listed, _, shared_lines = scan_functions.get(file, ([], {}, set()))
    for one in listed:
        if one["line"] in shared_lines or (file, one["line"], one["name"]) not in in_tree:
            continue
        names = set(opened.get((file, one["line"]), ()))
        # A link the scan made by a name no call seen here is written
        # with: the call is where mypy has no expression, as in an
        # annotation.
        known = noted.get((file, one["line"]), ())
        for name in one.get("calls", ()):
            if isinstance(name, str) and name not in known:
                names.add(name)
        functions.append(
            {
                "file": file,
                "line": one["line"],
                "resolved": True,
                "open": sorted(names),
            }
        )


def edge_key(found):
    return (
        found["file"],
        found["line"],
        found["caller_line"],
        found["callee_file"],
        found["callee_line"],
        found["kind"],
        found["candidates"],
        "\n".join(found["names"]),
    )


unique = []
for found in sorted(edges, key=edge_key):
    if not unique or edge_key(unique[-1]) != edge_key(found):
        unique.append(found)
functions.sort(key=lambda found: (found["file"], found["line"]))

answer = {
    "files": len(members),
    "failed": sorted(failed - left_out),
    "left_out": sorted(left_out),
    "edges": unique,
    "functions": functions,
}
ANSWER.write(json.dumps(answer, sort_keys=True))
ANSWER.flush()
