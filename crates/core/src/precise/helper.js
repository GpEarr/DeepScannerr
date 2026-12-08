// The TypeScript helper of DeepScannerr.
//
// Run by node, under its permission model, as
//
//   node DeepScannerrTypeScript.cjs check <typescript.js> <sources> <project.json>
//
// it asks the TypeScript compiler, used as a library, which function of
// the project each call of one project reaches, and prints the answer as
// JSON on standard output. It parses and checks types, and nothing else:
// nothing is emitted, no plugin and no transformer is loaded, no file is
// written.
//
// It never reads the scanned directory. <sources> holds copies the scan
// made: `files.json` lists the path of every JavaScript and TypeScript
// source, the copy of the one at position N being the file `N`;
// `symbols.json` lists, in the same order, the functions the scan declared
// in each (`line`, `end_line`, `name`); `configs.json` lists the
// configuration files copied, the one at position N being `configs/N`;
// `packages.json` lists the `package.json` files of the directory, the one
// at position N being `packages/N`. <project.json> names one project: its
// directory, the position of its configuration file, the positions of its
// sources. The compiler is given a host that serves these copies under
// their paths, in a root that does not exist, and the declarations of the
// language that the `typescript` package holds: no other file, and so no
// package of `node_modules`.
//
// The packages of the directory, the workspace of a monorepo, are linked
// by their names in a `node_modules` of that root, as a package manager
// links them: `import ... from "@scope/name"` then leads where the
// `package.json` of that package says (its `exports`, under the conditions
// of `customConditions`, its `types`, its `main`), to a source of the
// directory. A name two packages share is linked to neither.
//
// The functions are named as the scan names them: by the line it declared
// them at. A declaration of the compiler is the function of the scan with
// its name whose lines hold the line of that name; a call is written in
// the innermost function whose lines hold its line. Lines are counted on
// line feeds only, as the scan counts them.
//
// The answer:
//
//   files      how many sources of the project the compiler was given
//   failed     those it could not read (it does not understand their
//              syntax) and those with a call the types do not settle
//   edges      file, line, caller_line (0 outside any function),
//              callee_file, callee_line, kind, candidates, and for a call
//              `names`: the name it is written with, or the one another
//              module knows an imported name by, as the scan writes calls
//   functions  file, line, resolved, open: the names it calls that the
//              types do not settle
//
// The kinds: `static`, the function the call is bound to; `dispatch`, one
// of several the call may run (the methods of the classes that override or
// implement the one called, the declarations of a member of a union, the
// function a variable holds by its type), `candidates` telling how many;
// `value`, a function named and not called.

"use strict";

const fs = require("fs");
const path = require("path");

const ROOT = "/deepscannerr-project";
const MAX_DEPTH = 8;
const NOTHING = [];

function stop(code) {
  process.exit(code);
}

const args = process.argv.slice(2);
if (args.length !== 4 || args[0] !== "check") stop(2);

// Nothing is done outside the permission model: what this program cannot
// do is what node refuses, not what it is careful about.
const permission = process.permission;
if (!permission || permission.has("fs.write") || permission.has("child")) stop(5);

const slashes = (name) => name.split("\\").join("/");
// Strings in the order of their UTF-16 code units, as `sort()` puts them
// without a compare function: the same on every machine, unlike
// `localeCompare`.
const byCodeUnits = (a, b) => (a < b ? -1 : a > b ? 1 : 0);
const libraryPath = fs.realpathSync(args[1]);
const libDir = slashes(path.dirname(libraryPath));
const sourcesDir = args[2];
const ts = require(libraryPath);
const major = Number.parseInt(String(ts.version), 10);
if (major !== 5 && major !== 6) stop(3);

const readJson = (file) => JSON.parse(fs.readFileSync(file, "utf8"));
const files = readJson(path.join(sourcesDir, "files.json"));
const declared = readJson(path.join(sourcesDir, "symbols.json"));
const configs = readJson(path.join(sourcesDir, "configs.json"));
const manifests = readJson(path.join(sourcesDir, "packages.json"));
const project = readJson(args[3]);

const virtual = (relative) => ROOT + "/" + relative;
const ownOf = (object, key) =>
  object !== null && typeof object === "object" && Object.prototype.hasOwnProperty.call(object, key)
    ? object[key]
    : undefined;
const directoryOf = (name) => name.slice(0, Math.max(name.lastIndexOf("/"), 0));

// The copies, by the path the compiler knows them by.
const positions = new Map();
const directories = new Set([ROOT]);
files.forEach((relative, position) => {
  const name = virtual(relative);
  positions.set(name, position);
  for (let at = directoryOf(name); at.length > ROOT.length; at = directoryOf(at)) {
    if (directories.has(at)) break;
    directories.add(at);
  }
});
const configPositions = new Map();
configs.forEach((relative, position) => configPositions.set(virtual(relative), position));

// The `package.json` copies by the path the compiler knows them by, and the
// directory of each package by its name.
const MODULES = ROOT + "/node_modules";
const PACKAGE_NAME = /^(@[A-Za-z0-9~][A-Za-z0-9._~-]*\/)?[A-Za-z0-9~][A-Za-z0-9._~-]*$/;
const manifestPositions = new Map();
const packageDirectories = new Map();
const sharedNames = new Set();
manifests.forEach((relative, position) => {
  const name = virtual(relative);
  manifestPositions.set(name, position);
  for (let at = directoryOf(name); at.length > ROOT.length; at = directoryOf(at)) {
    if (directories.has(at)) break;
    directories.add(at);
  }
  let manifest;
  try {
    manifest = JSON.parse(fs.readFileSync(path.join(sourcesDir, "packages", String(position)), "utf8"));
  } catch (error) {
    return;
  }
  const named = ownOf(manifest, "name");
  if (typeof named !== "string" || named.length > 214 || !PACKAGE_NAME.test(named)) return;
  if (packageDirectories.has(named)) sharedNames.add(named);
  packageDirectories.set(named, directoryOf(name));
});
for (const named of sharedNames) packageDirectories.delete(named);
// The scopes of the packages linked, and the directory of the links.
const linkDirectories = new Set();
if (packageDirectories.size > 0) linkDirectories.add(MODULES);
for (const named of packageDirectories.keys()) {
  if (named.startsWith("@")) linkDirectories.add(MODULES + "/" + named.slice(0, named.indexOf("/")));
}

// Where a path through a link of a package leads: the same path in the
// directory of that package. Any other path is itself.
function real(name) {
  if (!name.startsWith(MODULES + "/")) return name;
  const parts = name.slice(MODULES.length + 1).split("/");
  const length = parts[0].startsWith("@") ? 2 : 1;
  if (parts.length < length) return name;
  const directory = packageDirectories.get(parts.slice(0, length).join("/"));
  if (directory === undefined) return name;
  return [directory, ...parts.slice(length)].join("/");
}

// A declaration file of the language: a file of the directory of the
// library, by its name, that is really there and not a link out of it.
const libraries = new Map();
function isLibrary(name) {
  let known = libraries.get(name);
  if (known === undefined) {
    known = false;
    if (name.startsWith(libDir + "/")) {
      const base = name.slice(libDir.length + 1);
      if (/^lib(\.[A-Za-z0-9_-]+)*\.d\.ts$/.test(base)) {
        try {
          known = slashes(fs.realpathSync(name)) === name && fs.statSync(name).isFile();
        } catch (error) {
          known = false;
        }
      }
    }
    libraries.set(name, known);
  }
  return known;
}

function textOf(name) {
  const position = positions.get(name);
  if (position !== undefined) {
    return fs.readFileSync(path.join(sourcesDir, String(position)), "utf8");
  }
  return isLibrary(name) ? fs.readFileSync(name, "utf8") : undefined;
}

// What the compiler may read besides the sources: the `package.json` of a
// package, which tells where its modules are.
function readable(name) {
  const position = manifestPositions.get(name);
  if (position !== undefined) {
    return fs.readFileSync(path.join(sourcesDir, "packages", String(position)), "utf8");
  }
  return textOf(name);
}

// ---------------------------------------------------------------- options

function configOf(name) {
  const position = configPositions.get(name);
  if (position === undefined) return undefined;
  try {
    const text = fs.readFileSync(path.join(sourcesDir, "configs", String(position)), "utf8");
    const parsed = ts.parseConfigFileTextToJson(name, text);
    const config = parsed && parsed.config;
    return config !== null && typeof config === "object" && !Array.isArray(config) ? config : undefined;
  } catch (error) {
    return undefined;
  }
}

// A path written in a configuration file of `directory`, when it stays in
// the project and out of node_modules.
function within(directory, written) {
  if (typeof written !== "string" || written.includes("\\") || written.includes("\0")) return undefined;
  if (written.startsWith("/") || /^[A-Za-z]:/.test(written) || written.includes("${")) return undefined;
  let name = path.posix.normalize(directory + "/" + written);
  if (name.length > 1 && name.endsWith("/")) name = name.slice(0, -1);
  if (name !== ROOT && !name.startsWith(ROOT + "/")) return undefined;
  if ((name + "/").includes("/node_modules/")) return undefined;
  return name;
}

// What a configuration file says of how a module is found, with what the
// files it extends say: a file of the project named by a relative path,
// and nothing else. `paths` is kept as written, with the directory its
// targets are relative to.
function settings(name, depth, seen) {
  const found = {
    paths: undefined,
    pathsBase: undefined,
    baseUrl: undefined,
    rootDirs: undefined,
    suffixes: undefined,
    conditions: undefined,
  };
  const config = depth <= MAX_DEPTH && !seen.has(name) ? configOf(name) : undefined;
  if (config === undefined) return found;
  seen.add(name);
  const directory = directoryOf(name);
  const extended = ownOf(config, "extends");
  for (const written of Array.isArray(extended) ? extended : [extended]) {
    if (typeof written !== "string" || !(written.startsWith("./") || written.startsWith("../"))) continue;
    let base = within(directory, written);
    if (base === undefined) continue;
    if (!base.endsWith(".json")) base += ".json";
    Object.assign(found, defined(settings(base, depth + 1, seen)));
  }
  const options = ownOf(config, "compilerOptions");
  const paths = ownOf(options, "paths");
  if (paths !== null && typeof paths === "object" && !Array.isArray(paths)) {
    found.paths = paths;
    found.pathsBase = directory;
  }
  const baseUrl = ownOf(options, "baseUrl");
  if (typeof baseUrl === "string") found.baseUrl = within(directory, baseUrl);
  const rootDirs = ownOf(options, "rootDirs");
  if (Array.isArray(rootDirs)) {
    found.rootDirs = rootDirs.map((written) => within(directory, written)).filter((name) => name !== undefined);
  }
  const suffixes = ownOf(options, "moduleSuffixes");
  if (Array.isArray(suffixes) && suffixes.every((suffix) => typeof suffix === "string" && /^[A-Za-z0-9._-]*$/.test(suffix))) {
    found.suffixes = suffixes;
  }
  const conditions = ownOf(options, "customConditions");
  if (
    Array.isArray(conditions) &&
    conditions.every((condition) => typeof condition === "string" && /^[A-Za-z0-9@._:/-]{1,128}$/.test(condition))
  ) {
    found.conditions = conditions;
  }
  return found;
}

function defined(object) {
  const kept = {};
  for (const key of Object.keys(object)) if (object[key] !== undefined) kept[key] = object[key];
  return kept;
}

// The patterns of `paths`, each with the places it stands for, as paths of
// the root the copies are served in. With a `baseUrl`, a name that is not
// relative is also looked for under it.
function patterns(found) {
  const mapped = new Map();
  const base = found.baseUrl !== undefined ? found.baseUrl : found.pathsBase;
  if (found.paths !== undefined && base !== undefined) {
    for (const pattern of Object.keys(found.paths)) {
      const targets = found.paths[pattern];
      if (!Array.isArray(targets) || pattern.includes("\0")) continue;
      const places = targets.map((target) => within(base, target)).filter((name) => name !== undefined);
      if (places.length > 0) mapped.set(pattern, places);
    }
  }
  if (found.baseUrl !== undefined) {
    mapped.set("*", (mapped.get("*") || []).concat([found.baseUrl + "/*"]));
  }
  return mapped;
}

function compilerOptions() {
  const options = {
    allowJs: true,
    checkJs: false,
    noEmit: true,
    allowImportingTsExtensions: true,
    skipLibCheck: true,
    skipDefaultLibCheck: true,
    strict: true,
    target: ts.ScriptTarget.ESNext,
    module: ts.ModuleKind.ESNext,
    moduleResolution: ts.ModuleResolutionKind.Bundler,
    jsx: ts.JsxEmit.Preserve,
    esModuleInterop: true,
    allowSyntheticDefaultImports: true,
    resolveJsonModule: false,
    // Only the packages of the directory are in `node_modules`: their
    // JavaScript sources are read as those of the project are.
    maxNodeModuleJsDepth: MAX_DEPTH,
    types: [],
    typeRoots: [],
    moduleDetection: ts.ModuleDetectionKind.Force,
  };
  if (typeof project.config !== "number" || configs[project.config] === undefined) return options;
  const name = virtual(configs[project.config]);
  const found = settings(name, 0, new Set());
  const mapped = patterns(found);
  // A file that only lists other files of its directory (`references`) and
  // leaves the options to them: their `paths` count where it has none.
  const references = ownOf(configOf(name), "references");
  for (const reference of Array.isArray(references) ? references : []) {
    let other = within(directoryOf(name), ownOf(reference, "path"));
    if (other === undefined) continue;
    if (!other.endsWith(".json")) other += "/tsconfig.json";
    if (other === name || directoryOf(other) !== directoryOf(name)) continue;
    for (const [pattern, places] of patterns(settings(other, 0, new Set()))) {
      if (!mapped.has(pattern)) mapped.set(pattern, places);
    }
  }
  if (mapped.size > 0) {
    options.paths = {};
    for (const [pattern, places] of mapped) {
      Object.defineProperty(options.paths, pattern, { value: places, enumerable: true });
    }
  }
  if (found.rootDirs !== undefined && found.rootDirs.length > 0) options.rootDirs = found.rootDirs;
  if (found.suffixes !== undefined && found.suffixes.length > 0) options.moduleSuffixes = found.suffixes;
  if (found.conditions !== undefined && found.conditions.length > 0) options.customConditions = found.conditions;
  return options;
}

// ---------------------------------------------------------------- program

const host = {
  getSourceFile(name, languageVersion) {
    const text = textOf(real(name));
    return text === undefined ? undefined : ts.createSourceFile(name, text, languageVersion, true);
  },
  getDefaultLibFileName: (options) => libDir + "/" + ts.getDefaultLibFileName(options),
  getDefaultLibLocation: () => libDir,
  writeFile() {},
  getCurrentDirectory: () => ROOT,
  getDirectories: () => [],
  getCanonicalFileName: (name) => name,
  useCaseSensitiveFileNames: () => true,
  getNewLine: () => "\n",
  fileExists: (name) => {
    const at = real(name);
    return positions.has(at) || manifestPositions.has(at) || isLibrary(at);
  },
  readFile: (name) => readable(real(name)),
  directoryExists: (name) => {
    const plain = name.length > 1 && name.endsWith("/") ? name.slice(0, -1) : name;
    const at = real(plain);
    return directories.has(at) || linkDirectories.has(at) || at === libDir;
  },
  realpath: (name) => real(name),
};

const rootNames = [];
for (const position of project.files) {
  if (typeof files[position] === "string") rootNames.push(virtual(files[position]));
}
const program = ts.createProgram({ rootNames, options: compilerOptions(), host });
const checker = program.getTypeChecker();
const Kind = ts.SyntaxKind;

const relativeOf = (sourceFile) => files[positions.get(sourceFile.fileName)];
const isProject = (sourceFile) => positions.has(sourceFile.fileName);

// The sources whose syntax the compiler does not understand: what it says
// of them is not relied on.
const unreadFiles = new Map();
function unread(sourceFile) {
  let known = unreadFiles.get(sourceFile.fileName);
  if (known === undefined) {
    try {
      known = program.getSyntacticDiagnostics(sourceFile).length > 0;
    } catch (error) {
      known = true;
    }
    unreadFiles.set(sourceFile.fileName, known);
  }
  return known;
}

// Every node below `root`, parents first, without recursion: a source may
// be nested deeper than the stack allows.
function walk(root, visit) {
  const pending = [root];
  while (pending.length > 0) {
    const node = pending.pop();
    visit(node);
    const from = pending.length;
    ts.forEachChild(node, (child) => {
      pending.push(child);
    });
    for (let low = from, high = pending.length - 1; low < high; low++, high--) {
      const swapped = pending[low];
      pending[low] = pending[high];
      pending[high] = swapped;
    }
  }
}

// ------------------------------------------------------------------ lines

const lineStarts = new Map();
function lineOf(sourceFile, position) {
  let starts = lineStarts.get(sourceFile.fileName);
  if (starts === undefined) {
    starts = [0];
    const text = sourceFile.text;
    for (let at = text.indexOf("\n"); at !== -1; at = text.indexOf("\n", at + 1)) starts.push(at + 1);
    lineStarts.set(sourceFile.fileName, starts);
  }
  let low = 0;
  let high = starts.length - 1;
  while (low < high) {
    const middle = (low + high + 1) >> 1;
    if (starts[middle] <= position) low = middle;
    else high = middle - 1;
  }
  return low + 1;
}

// -------------------------------------------------- the functions of the scan

const functionsOf = new Map();
function functionsIn(sourceFile) {
  let known = functionsOf.get(sourceFile.fileName);
  if (known === undefined) {
    const listed = declared[positions.get(sourceFile.fileName)];
    const all = Array.isArray(listed) ? listed : [];
    const count = new Map();
    for (const one of all) count.set(one.line, (count.get(one.line) || 0) + 1);
    // Two functions declared at one line cannot be told apart by it.
    const shared = new Set();
    for (const [line, times] of count) if (times > 1) shared.add(line);
    known = { all, shared };
    functionsOf.set(sourceFile.fileName, known);
  }
  return known;
}

// The innermost function whose lines hold `line`: the one of the fewest
// lines, the first of them. `name` narrows it to the functions of a name.
function enclosing(sourceFile, line, name) {
  let found;
  for (const one of functionsIn(sourceFile).all) {
    if (one.line > line || line > one.end_line) continue;
    if (name !== undefined && one.name !== name) continue;
    if (found === undefined || one.end_line - one.line < found.end_line - found.line) found = one;
  }
  return found;
}

const isShared = (sourceFile, found) => functionsIn(sourceFile).shared.has(found.line);

// The function a node is written in, as the scan has it: by its line.
// `told` is false when the line does not tell: the function it names is
// not the one the node is really in (a function written on the line of
// other code), or shares its line with another. What is written there is
// then left as the scan linked it.
function writtenIn(sourceFile, node) {
  const byLine = enclosing(sourceFile, lineOf(sourceFile, node.getStart(sourceFile)));
  let really;
  for (let at = node.parent; at !== undefined && really === undefined; at = at.parent) {
    let declaration = at;
    if (isInlineFunction(at) && at.parent !== undefined && at.parent.kind === Kind.VariableDeclaration && at.parent.initializer === at) {
      declaration = at.parent;
    }
    if (!isFunctionLike(declaration) && declaration.kind !== Kind.SetAccessor) continue;
    const name = declaration.kind === Kind.Constructor ? "constructor" : nameText(declaration.name);
    if (name === undefined) continue;
    const keyword =
      declaration.kind === Kind.Constructor
        ? declaration.getChildren(sourceFile).find((child) => child.kind === Kind.ConstructorKeyword)
        : declaration.name;
    really = enclosing(sourceFile, lineOf(sourceFile, (keyword || declaration).getStart(sourceFile)), name);
  }
  if (really !== byLine) return { caller: byLine, told: false };
  if (byLine !== undefined && isShared(sourceFile, byLine)) return { caller: byLine, told: false };
  return { caller: byLine, told: true };
}

// ----------------------------------------------------------- declarations

const hasModifier = (node, kind) =>
  Array.isArray(node.modifiers) && node.modifiers.some((modifier) => modifier.kind === kind);

const isInlineFunction = (node) =>
  node !== undefined && (node.kind === Kind.ArrowFunction || node.kind === Kind.FunctionExpression);

function unwrapped(node) {
  while (
    node !== undefined &&
    (node.kind === Kind.ParenthesizedExpression ||
      node.kind === Kind.AsExpression ||
      node.kind === Kind.NonNullExpression ||
      node.kind === Kind.TypeAssertionExpression ||
      node.kind === Kind.SatisfiesExpression)
  ) {
    node = node.expression;
  }
  return node;
}

// A declaration that is a function of the scan, when the scan declared it.
function isFunctionLike(node) {
  switch (node.kind) {
    case Kind.FunctionDeclaration:
    case Kind.MethodDeclaration:
    case Kind.MethodSignature:
    case Kind.Constructor:
    case Kind.GetAccessor:
      return true;
    case Kind.VariableDeclaration:
      return isInlineFunction(node.initializer);
    default:
      return false;
  }
}

const nameText = (name) =>
  name !== undefined &&
  (name.kind === Kind.Identifier ||
    name.kind === Kind.PrivateIdentifier ||
    name.kind === Kind.StringLiteral ||
    name.kind === Kind.NoSubstitutionTemplateLiteral)
    ? name.text
    : undefined;

// The declaration with a body that an overload signature stands for: the
// function, the method or the constructor written after it.
function implementation(node) {
  if (node.body !== undefined) return node;
  const container = node.parent;
  if (container === undefined) return node;
  if (node.kind === Kind.Constructor) {
    return (container.members || NOTHING).find((member) => member.kind === Kind.Constructor && member.body !== undefined) || node;
  }
  const name = nameText(node.name);
  if (name === undefined) return node;
  if (node.kind === Kind.MethodDeclaration) {
    const fixed = hasModifier(node, Kind.StaticKeyword);
    return (
      (container.members || NOTHING).find(
        (member) =>
          member.kind === Kind.MethodDeclaration &&
          member.body !== undefined &&
          nameText(member.name) === name &&
          hasModifier(member, Kind.StaticKeyword) === fixed,
      ) || node
    );
  }
  if (node.kind === Kind.FunctionDeclaration) {
    return (
      (container.statements || NOTHING).find(
        (statement) => statement.kind === Kind.FunctionDeclaration && statement.body !== undefined && nameText(statement.name) === name,
      ) || node
    );
  }
  return node;
}

// Whether declarations are all written in one place: the signatures of one
// function, of one method of a class, or of one method of an interface,
// which may be declared in several parts.
function sameOwner(declarations) {
  const owner = (declaration) => {
    const parent = declaration.parent;
    if (parent !== undefined && parent.kind === Kind.InterfaceDeclaration) {
      return checker.getSymbolAtLocation(parent.name) || parent;
    }
    return parent;
  };
  const first = owner(declarations[0]);
  return declarations.every((declaration) => owner(declaration) === first);
}

// The function of the scan a declaration is: `undefined` when it is not of
// the project, `null` when it is and the scan has no function for it, or
// none that its line tells apart.
function functionOf(node) {
  const sourceFile = node.getSourceFile();
  if (!isProject(sourceFile)) return undefined;
  if (unread(sourceFile)) return null;
  if (node.kind !== Kind.VariableDeclaration && node.kind !== Kind.MethodSignature && node.kind !== Kind.GetAccessor) {
    node = implementation(node);
  }
  let name;
  let position;
  if (node.kind === Kind.Constructor) {
    name = "constructor";
    const keyword = node.getChildren(sourceFile).find((child) => child.kind === Kind.ConstructorKeyword);
    position = (keyword || node).getStart(sourceFile);
  } else {
    name = nameText(node.name);
    if (name === undefined) return null;
    position = node.name.getStart(sourceFile);
  }
  const found = enclosing(sourceFile, lineOf(sourceFile, position), name);
  if (found === undefined || isShared(sourceFile, found)) return null;
  return { file: relativeOf(sourceFile), line: found.line };
}

// ---------------------------------------------------------------- symbols

const isLoose = (type) =>
  type === undefined ||
  (type.flags & (ts.TypeFlags.Any | ts.TypeFlags.Unknown)) !== 0 ||
  ((type.flags & ts.TypeFlags.Union) !== 0 && type.types.some(isLoose));

function aliased(symbol) {
  if (symbol !== undefined && (symbol.flags & ts.SymbolFlags.Alias) !== 0) {
    try {
      return checker.getAliasedSymbol(symbol);
    } catch (error) {
      return undefined;
    }
  }
  return symbol;
}

const isConstant = (declaration) =>
  declaration.parent !== undefined &&
  declaration.parent.kind === Kind.VariableDeclarationList &&
  (declaration.parent.flags & ts.NodeFlags.Const) !== 0;

const isReference = (node) =>
  node !== undefined && (node.kind === Kind.Identifier || node.kind === Kind.PropertyAccessExpression);

const symbolAt = (node) => checker.getSymbolAtLocation(node.kind === Kind.PropertyAccessExpression ? node.name : node);

// What a declaration that is not a function stands for, when it only
// names something else: `{ run }`, `{ run: start }`, `const run = start`,
// `exports.run = start`. `null` when it holds a value that is not said by
// a name: what it holds is then known by its type only.
function passedOn(declaration) {
  switch (declaration.kind) {
    case Kind.ShorthandPropertyAssignment:
      return checker.getShorthandAssignmentValueSymbol(declaration) || null;
    case Kind.PropertyAssignment: {
      const value = unwrapped(declaration.initializer);
      return isReference(value) ? symbolAt(value) || null : null;
    }
    case Kind.VariableDeclaration: {
      const value = unwrapped(declaration.initializer);
      return isConstant(declaration) && isReference(value) ? symbolAt(value) || null : null;
    }
    case Kind.ExportAssignment: {
      const value = unwrapped(declaration.expression);
      return isReference(value) ? symbolAt(value) || null : null;
    }
    case Kind.BindingElement: {
      // const { run, start: begin } = lib
      const pattern = declaration.parent;
      const variable = pattern !== undefined ? pattern.parent : undefined;
      if (
        pattern === undefined ||
        pattern.kind !== Kind.ObjectBindingPattern ||
        variable === undefined ||
        variable.kind !== Kind.VariableDeclaration ||
        !isConstant(variable) ||
        variable.initializer === undefined ||
        declaration.dotDotDotToken !== undefined ||
        declaration.initializer !== undefined
      ) {
        return null;
      }
      const name = nameText(declaration.propertyName || declaration.name);
      if (name === undefined) return null;
      return checker.getPropertyOfType(checker.getTypeAtLocation(variable.initializer), name) || null;
    }
    case Kind.BinaryExpression:
    case Kind.PropertyAccessExpression:
    case Kind.ElementAccessExpression: {
      // JavaScript: exports.run = start, module.exports.run = start
      const assignment = declaration.kind === Kind.BinaryExpression ? declaration : declaration.parent;
      if (
        assignment === undefined ||
        assignment.kind !== Kind.BinaryExpression ||
        assignment.operatorToken.kind !== Kind.EqualsToken
      ) {
        return null;
      }
      const value = unwrapped(assignment.right);
      return isReference(value) ? symbolAt(value) || null : null;
    }
    default:
      return null;
  }
}

// Whether a declaration holds a function written in place, which the scan
// does not declare: a class field, a property of an object, an assignment.
function holdsInline(declaration) {
  switch (declaration.kind) {
    case Kind.PropertyAssignment:
    case Kind.PropertyDeclaration:
      return isInlineFunction(unwrapped(declaration.initializer));
    case Kind.BinaryExpression:
      return isInlineFunction(unwrapped(declaration.right));
    case Kind.PropertyAccessExpression:
    case Kind.ElementAccessExpression:
      return (
        declaration.parent !== undefined &&
        declaration.parent.kind === Kind.BinaryExpression &&
        isInlineFunction(unwrapped(declaration.parent.right))
      );
    default:
      return false;
  }
}

// Whether a declaration of the project is ambient: in a `.d.ts` file, or
// written with `declare`. Its body is elsewhere, in the `.js` file it types.
const isAmbient = (declaration) =>
  isProject(declaration.getSourceFile()) &&
  (declaration.getSourceFile().isDeclarationFile || (declaration.flags & ts.NodeFlags.Ambient) !== 0);

// What a name stands for: the declarations of functions it is bound to,
// through imports, exports and the names that only pass a function on.
//
//   functions  the declarations that are functions
//   loose      it cannot be told: no symbol, or one of unknown origin
//   held       a declaration holds a value known by its type only
//   member     a declaration is a member of an interface or of an object
//              type of the project, which any object of that shape fills,
//              or a property of a class of the project that holds a
//              function known by its type only, which any code may set
function bound(symbol) {
  const result = { functions: [], loose: false, held: false, member: false, symbol: undefined };
  const seen = new Set();
  const follow = (from, depth) => {
    const symbol = aliased(from);
    if (symbol === undefined || depth > MAX_DEPTH) {
      result.loose = true;
      return;
    }
    if (seen.has(symbol)) return;
    seen.add(symbol);
    if (result.symbol === undefined) result.symbol = symbol;
    const declarations = symbol.declarations;
    if (!Array.isArray(declarations) || declarations.length === 0) {
      result.loose = true;
      return;
    }
    for (const declaration of declarations) {
      if (isFunctionLike(declaration)) {
        result.functions.push(declaration);
        if (isAmbient(declaration)) result.member = true;
        const owner = declaration.parent;
        if (
          declaration.kind === Kind.MethodSignature &&
          owner !== undefined &&
          (owner.kind === Kind.InterfaceDeclaration || owner.kind === Kind.TypeLiteral) &&
          isProject(declaration.getSourceFile())
        ) {
          result.member = true;
        }
        continue;
      }
      switch (declaration.kind) {
        case Kind.SetAccessor:
        case Kind.ClassDeclaration:
        case Kind.ClassExpression:
        case Kind.InterfaceDeclaration:
        case Kind.ModuleDeclaration:
        case Kind.EnumDeclaration:
        case Kind.TypeAliasDeclaration:
        case Kind.SourceFile:
          continue;
        default:
      }
      if (holdsInline(declaration)) continue;
      const next = passedOn(declaration);
      if (next === null) {
        result.held = true;
        const owner = declaration.parent;
        if (
          declaration.kind === Kind.PropertySignature &&
          owner !== undefined &&
          (owner.kind === Kind.InterfaceDeclaration || owner.kind === Kind.TypeLiteral) &&
          isProject(declaration.getSourceFile())
        ) {
          result.member = true;
        }
        // `render: () => void` in a class, `constructor(private save: ...)`:
        // what is assigned to it is not followed.
        if (
          (declaration.kind === Kind.PropertyDeclaration ||
            (declaration.kind === Kind.Parameter && ts.isParameterPropertyDeclaration(declaration, declaration.parent))) &&
          isProject(declaration.getSourceFile())
        ) {
          result.member = true;
        }
      } else {
        follow(next, depth + 1);
      }
    }
  };
  follow(symbol, 0);
  return result;
}

// ---------------------------------------------------------------- classes

// The classes and the interfaces of the program that say they extend or
// implement another, by the one they name.
let derivedFrom;
function derivations() {
  if (derivedFrom !== undefined) return derivedFrom;
  derivedFrom = new Map();
  for (const sourceFile of program.getSourceFiles()) {
    if (!isProject(sourceFile) || unread(sourceFile)) continue;
    walk(sourceFile, (node) => {
      if (
        (node.kind !== Kind.ClassDeclaration && node.kind !== Kind.ClassExpression && node.kind !== Kind.InterfaceDeclaration) ||
        !Array.isArray(node.heritageClauses)
      ) {
        return;
      }
      let own;
      try {
        own = node.name !== undefined ? checker.getSymbolAtLocation(node.name) : node.symbol;
      } catch (error) {
        own = undefined;
      }
      if (own === undefined) return;
      const derives = (base) => {
        if (base === undefined || base === own) return;
        if (!derivedFrom.has(base)) derivedFrom.set(base, new Set());
        derivedFrom.get(base).add(own);
      };
      for (const clause of node.heritageClauses) {
        for (const named of clause.types) {
          const expression = unwrapped(named.expression);
          try {
            if (isReference(expression)) {
              derives(aliased(symbolAt(expression)));
            } else if (clause.token === Kind.ExtendsKeyword && (own.flags & ts.SymbolFlags.Class) !== 0) {
              // `class Sub extends Timed(Base)`: what is extended is worked
              // out by a call, and known by its type.
              const bases = new Set();
              for (const type of checker.getBaseTypes(checker.getDeclaredTypeOfSymbol(own))) namedTypes(type, 0, bases);
              for (const base of bases) derives(base);
            }
          } catch (error) {
            // A class the compiler cannot place derives from nothing known.
          }
        }
      }
    });
  }
  return derivedFrom;
}

// Every class of the project that says it extends or implements one of
// `bases`, directly or through others.
function heirs(bases) {
  const map = derivations();
  const seen = new Set(bases);
  const pending = [...bases];
  const found = [];
  while (pending.length > 0) {
    for (const derived of map.get(pending.pop()) || NOTHING) {
      if (seen.has(derived)) continue;
      seen.add(derived);
      pending.push(derived);
      if ((derived.flags & ts.SymbolFlags.Class) !== 0) found.push(derived);
    }
  }
  return found;
}

// The classes and interfaces a value of `type` is declared to be.
function namedTypes(type, depth, into) {
  if (type === undefined || depth > MAX_DEPTH) return;
  if ((type.flags & (ts.TypeFlags.Union | ts.TypeFlags.Intersection)) !== 0) {
    for (const part of type.types) namedTypes(part, depth + 1, into);
    return;
  }
  if ((type.flags & ts.TypeFlags.TypeParameter) !== 0) {
    namedTypes(checker.getBaseConstraintOfType(type), depth + 1, into);
    return;
  }
  if (type.symbol !== undefined) into.add(type.symbol);
  if (type.aliasSymbol !== undefined) into.add(type.aliasSymbol);
}

// Whether a member is one a class that derives may give its own: not a
// constructor, not static, not private.
function overridable(declaration) {
  if (declaration.kind === Kind.Constructor || declaration.name === undefined) return false;
  if (declaration.name.kind === Kind.PrivateIdentifier) return false;
  if (hasModifier(declaration, Kind.StaticKeyword) || hasModifier(declaration, Kind.PrivateKeyword)) return false;
  const owner = declaration.parent;
  return (
    owner !== undefined &&
    (owner.kind === Kind.ClassDeclaration ||
      owner.kind === Kind.ClassExpression ||
      owner.kind === Kind.InterfaceDeclaration ||
      owner.kind === Kind.TypeLiteral)
  );
}

// ---------------------------------------------------------------- answers

const edges = [];
const opened = new Map();
const failed = new Set();
let filesGiven = 0;

// What one source says, kept apart until all of it is read.
let current;

function open(caller, names) {
  if (caller === undefined) return;
  let known = current.opened.get(caller.line);
  if (known === undefined) {
    known = new Set();
    current.opened.set(caller.line, known);
  }
  for (const name of names) if (typeof name === "string") known.add(name);
}

function edge(sourceFile, line, caller, target, kind, candidates, names) {
  current.edges.push({
    file: relativeOf(sourceFile),
    line,
    caller_line: caller === undefined ? 0 : caller.line,
    callee_file: target.file,
    callee_line: target.line,
    kind,
    candidates,
    names: names === undefined ? [] : names,
  });
}

// The functions of the scan among `declarations`, each once; `lost` tells
// whether one of the project is not a function the scan can name.
function targetsOf(declarations) {
  const targets = [];
  let lost = false;
  for (const declaration of declarations) {
    const target = functionOf(declaration);
    if (target === null) lost = true;
    else if (target !== undefined && !targets.some((known) => known.file === target.file && known.line === target.line)) {
      targets.push(target);
    }
  }
  return { targets, lost };
}

// The name another module knows an imported name by: `run` for
// `import { run as start }` and for `const { run: start } = require(...)`.
function originalNames(symbol) {
  const names = [];
  for (const declaration of (symbol !== undefined && symbol.declarations) || NOTHING) {
    if (
      (declaration.kind === Kind.ImportSpecifier || declaration.kind === Kind.BindingElement) &&
      declaration.propertyName !== undefined
    ) {
      names.push(nameText(declaration.propertyName));
    }
  }
  return names;
}

function isCallee(node) {
  let at = node;
  while (
    at.parent !== undefined &&
    (at.parent.kind === Kind.ParenthesizedExpression ||
      at.parent.kind === Kind.AsExpression ||
      at.parent.kind === Kind.NonNullExpression ||
      at.parent.kind === Kind.TypeAssertionExpression ||
      at.parent.kind === Kind.SatisfiesExpression)
  ) {
    at = at.parent;
  }
  const parent = at.parent;
  if (parent === undefined) return false;
  if (parent.kind === Kind.CallExpression || parent.kind === Kind.NewExpression) return parent.expression === at;
  return parent.kind === Kind.TaggedTemplateExpression && parent.tag === at;
}

// A call: `f()`, `a.f()`, `a["f"]()`, `new C()`, `super()`, a tagged
// template.
function call(sourceFile, node) {
  const line = lineOf(sourceFile, node.getStart(sourceFile));
  const { caller, told } = writtenIn(sourceFile, node);
  const callee = unwrapped(node.kind === Kind.TaggedTemplateExpression ? node.tag : node.expression);
  if (callee === undefined || callee.kind === Kind.ImportKeyword) return;
  const built = node.kind === Kind.NewExpression || callee.kind === Kind.SuperKeyword;

  let nameNode;
  let receiver;
  if (callee.kind === Kind.Identifier) {
    nameNode = callee;
  } else if (callee.kind === Kind.PropertyAccessExpression) {
    nameNode = callee.name;
    receiver = callee.expression;
  } else if (
    callee.kind === Kind.ElementAccessExpression &&
    callee.argumentExpression !== undefined &&
    (callee.argumentExpression.kind === Kind.StringLiteral ||
      callee.argumentExpression.kind === Kind.NoSubstitutionTemplateLiteral)
  ) {
    nameNode = callee.argumentExpression;
    receiver = callee.expression;
  } else if (callee.kind !== Kind.SuperKeyword) {
    // What is called is worked out where the call is: the scan names no
    // function for it either.
    return;
  }
  const written = [nameNode !== undefined ? nameText(nameNode) : undefined];
  if (built) written.push("constructor");
  const unsettled = () => {
    current.failed = true;
    open(caller, written);
  };
  if (!told) {
    if (caller !== undefined && !isShared(sourceFile, caller)) {
      written.push(...originalNames(nameNode !== undefined ? checker.getSymbolAtLocation(nameNode) : undefined));
      open(caller, written);
    }
    return;
  }

  try {
    const symbol = nameNode !== undefined ? checker.getSymbolAtLocation(nameNode) : undefined;
    // `require("./module")`, which the compiler itself reads as an import
    // where it is one, is not a call of a function of the project.
    if (
      callee.kind === Kind.Identifier &&
      callee.text === "require" &&
      (symbol === undefined || !Array.isArray(symbol.declarations) || symbol.declarations.length === 0)
    ) {
      return;
    }
    // A name the compiler reads in an ambient declaration keeps its syntactic
    // links: the body is in another file, and the compiler edges point there.
    const target = aliased(symbol);
    const ambient = target !== undefined && (target.declarations || NOTHING).some(isAmbient);
    const original = originalNames(symbol).filter((name) => typeof name === "string");
    written.push(...original);
    // The name the scan writes the call with: the one the other module
    // knows, for an imported name.
    const names = original.length > 0 ? [...new Set(original)].sort(byCodeUnits) : written.slice(0, 1).filter((name) => typeof name === "string");
    if (isLoose(checker.getTypeAtLocation(callee))) {
      unsettled();
      return;
    }

    if (built) {
      // The constructor the compiler binds, which a class may inherit.
      const signature = checker.getResolvedSignature(node);
      const declaration = signature !== undefined ? signature.declaration : undefined;
      if (declaration === undefined || declaration.kind !== Kind.Constructor) {
        // What is built is not known by its type, as `this.constructor`
        // is: a `Function`, which says nothing of what it builds.
        if (
          declaration === undefined &&
          callee.kind !== Kind.SuperKeyword &&
          checker.getSignaturesOfType(checker.getTypeAtLocation(callee), ts.SignatureKind.Construct).length === 0
        ) {
          unsettled();
          if (ambient) open(caller, written);
          return;
        }
        // A class without a constructor of its own, or a function used as
        // one in JavaScript.
        if (declaration !== undefined && isFunctionLike(declaration)) {
          const found = targetsOf([declaration]);
          for (const target of found.targets) edge(sourceFile, line, caller, target, "static", 0, names);
          if (found.lost) open(caller, written);
        }
        if (ambient) open(caller, written);
        return;
      }
      const found = targetsOf([declaration]);
      for (const target of found.targets) edge(sourceFile, line, caller, target, "static", 0, names);
      if (found.lost || ambient) open(caller, written);
      return;
    }

    const found = bound(symbol);
    if (found.loose) {
      unsettled();
      return;
    }
    let declarations = found.functions;
    // Of the signatures of one function, the one the compiler chose. The
    // declarations of a member of a union are not signatures of one
    // function: each of them may run.
    if (declarations.length > 1 && sameOwner(declarations)) {
      const signature = checker.getResolvedSignature(node);
      const chosen = signature !== undefined ? signature.declaration : undefined;
      if (chosen !== undefined && declarations.includes(chosen)) declarations = [chosen];
    }
    const direct = targetsOf(declarations);
    let lost = direct.lost;

    // What the classes that derive from the type of the receiver give the
    // member, when it is one they may give their own.
    const dispatched = [];
    if (receiver !== undefined && receiver.kind !== Kind.SuperKeyword && found.symbol !== undefined) {
      const members = (found.symbol.declarations || NOTHING).filter(overridable);
      if (members.length > 0) {
        const bases = new Set();
        namedTypes(checker.getTypeAtLocation(receiver), 0, bases);
        const name = found.symbol.name;
        for (const heir of heirs(bases)) {
          const member = checker.getPropertyOfType(checker.getDeclaredTypeOfSymbol(heir), name);
          const own = bound(member);
          const given = targetsOf(own.functions);
          lost = lost || given.lost;
          for (const target of given.targets) {
            const known = (one) => one.file === target.file && one.line === target.line;
            if (!direct.targets.some(known) && !dispatched.some(known)) dispatched.push(target);
          }
        }
      }
    }

    // What a variable or a property holds, by its type: the function its
    // signature was declared by.
    const held = [];
    if (found.held && direct.targets.length === 0) {
      const signature = checker.getResolvedSignature(node);
      let declaration = signature !== undefined ? signature.declaration : undefined;
      if (isInlineFunction(declaration) && declaration.parent.kind === Kind.VariableDeclaration && declaration.parent.initializer === declaration) {
        declaration = declaration.parent;
      }
      if (declaration !== undefined && isFunctionLike(declaration) && declaration.kind !== Kind.MethodSignature) {
        held.push(...targetsOf([declaration]).targets);
      }
    }

    const several = direct.targets.length > 1;
    const candidates = (several ? direct.targets.length : 0) + dispatched.length + held.length;
    for (const target of direct.targets) {
      edge(sourceFile, line, caller, target, several ? "dispatch" : "static", several ? candidates : 0, names);
    }
    for (const target of dispatched.concat(held)) edge(sourceFile, line, caller, target, "dispatch", candidates, names);
    if (lost || found.member || ambient) open(caller, written);
  } catch (error) {
    unsettled();
  }
}

// Whether a name stands where a type is written.
function inType(node) {
  for (let at = node.parent; at !== undefined; at = at.parent) {
    if (at.kind >= Kind.FirstTypeNode && at.kind <= Kind.LastTypeNode) return true;
    if (at.kind === Kind.ExpressionWithTypeArguments || at.kind === Kind.HeritageClause) return true;
    if (at.kind === Kind.Block || at.kind === Kind.SourceFile || isInlineFunction(at)) return false;
  }
  return false;
}

// Whether a node outside any function is among the arguments of a call.
function isArgument(node) {
  for (let at = node; at.parent !== undefined; at = at.parent) {
    const parent = at.parent;
    if ((parent.kind === Kind.CallExpression || parent.kind === Kind.NewExpression) && parent.expression !== at) return true;
    if (parent.kind === Kind.SourceFile || parent.kind === Kind.Block) return false;
  }
  return false;
}

// A function named and not called: passed, stored, returned.
function value(sourceFile, node) {
  const parent = node.parent;
  if (parent === undefined) return;
  let whole = node;
  let symbolOf = () => checker.getSymbolAtLocation(node);
  if (parent.kind === Kind.PropertyAccessExpression) {
    if (parent.name === node) {
      whole = parent;
    } else {
      // The object a member is read from, but for `f.call(x)`,
      // `f.apply(x)` and `f.bind(x)`, which name the function `f`.
      const member = parent.name.text;
      if (member !== "call" && member !== "apply" && member !== "bind") return;
    }
  } else if (parent.kind === Kind.ShorthandPropertyAssignment) {
    if (parent.name !== node) return;
    symbolOf = () => checker.getShorthandAssignmentValueSymbol(parent);
  } else if (parent.name === node) {
    return;
  }
  const around = whole.parent;
  switch (around.kind) {
    case Kind.ImportSpecifier:
    case Kind.ImportClause:
    case Kind.NamespaceImport:
    case Kind.ImportEqualsDeclaration:
    case Kind.ExportSpecifier:
    case Kind.ExportAssignment:
    case Kind.NamespaceExport:
    case Kind.QualifiedName:
    case Kind.JsxOpeningElement:
    case Kind.JsxSelfClosingElement:
    case Kind.JsxClosingElement:
    case Kind.TypeOfExpression:
    case Kind.LabeledStatement:
    case Kind.BreakStatement:
    case Kind.ContinueStatement:
      return;
    case Kind.BinaryExpression:
      if (around.left === whole && around.operatorToken.kind === Kind.EqualsToken) return;
      break;
    case Kind.PropertyAccessExpression: {
      // `a.f.call(x)` names `a.f`; `a.f.length` reads from it.
      const member = around.name.text;
      if (around.name === whole || (member !== "call" && member !== "apply" && member !== "bind")) return;
      break;
    }
    default:
  }
  if (isCallee(whole) || inType(whole)) return;

  const line = lineOf(sourceFile, node.getStart(sourceFile));
  const { caller, told } = writtenIn(sourceFile, node);
  if (!told || (caller === undefined && !isArgument(whole))) return;
  try {
    const found = bound(symbolOf());
    const named = found.functions.filter((declaration) => declaration.kind !== Kind.GetAccessor && declaration.kind !== Kind.Constructor);
    for (const target of targetsOf(named).targets) edge(sourceFile, line, caller, target, "value", 0);
  } catch (error) {
    // A name the compiler cannot place names no function.
  }
}

for (const name of rootNames) {
  const sourceFile = program.getSourceFile(name);
  if (sourceFile === undefined || !isProject(sourceFile)) continue;
  filesGiven += 1;
  if (unread(sourceFile)) {
    failed.add(relativeOf(sourceFile));
    continue;
  }
  current = { edges: [], opened: new Map(), failed: false };
  try {
    walk(sourceFile, (node) => {
      if (node.kind === Kind.CallExpression || node.kind === Kind.NewExpression || node.kind === Kind.TaggedTemplateExpression) {
        call(sourceFile, node);
      } else if (node.kind === Kind.Identifier) {
        value(sourceFile, node);
      }
    });
  } catch (error) {
    // What was read of it is not kept: its links stay the ones of the scan.
    unreadFiles.set(sourceFile.fileName, true);
    failed.add(relativeOf(sourceFile));
    continue;
  }
  if (current.failed) failed.add(relativeOf(sourceFile));
  for (const found of current.edges) edges.push(found);
  opened.set(sourceFile.fileName, current.opened);
}

// A function of a source that was read is settled, but for the names left
// open; a function that shares its line with another is not told.
const functions = [];
for (const name of rootNames) {
  const sourceFile = program.getSourceFile(name);
  if (sourceFile === undefined || !isProject(sourceFile) || unread(sourceFile)) continue;
  const known = functionsIn(sourceFile);
  const names = opened.get(sourceFile.fileName) || new Map();
  for (const one of known.all) {
    if (known.shared.has(one.line)) continue;
    functions.push({
      file: relativeOf(sourceFile),
      line: one.line,
      resolved: true,
      open: [...(names.get(one.line) || NOTHING)].sort(byCodeUnits),
    });
  }
}

const order = (left, right) => (left < right ? -1 : left > right ? 1 : 0);
const edgeKey = (found) => [
  found.file,
  found.line,
  found.caller_line,
  found.callee_file,
  found.callee_line,
  found.kind,
  found.candidates,
  found.names.join("\n"),
];
const compare = (left, right) => {
  const [a, b] = [edgeKey(left), edgeKey(right)];
  for (let at = 0; at < a.length; at++) {
    const by = order(a[at], b[at]);
    if (by !== 0) return by;
  }
  return 0;
};
edges.sort(compare);
const unique = edges.filter((found, at) => at === 0 || compare(edges[at - 1], found) !== 0);
functions.sort((left, right) => order(left.file, right.file) || left.line - right.line);

// An edge to a function of a source that could not be read after all is
// not given: its lines are not relied on.
const answer = {
  files: filesGiven,
  failed: [...failed].sort(byCodeUnits),
  edges: unique.filter((found) => !unreadFiles.get(virtual(found.callee_file))),
  functions,
};
process.stdout.write(JSON.stringify(answer));
