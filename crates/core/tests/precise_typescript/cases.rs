// Generated from the reference results of the design: for each project
// of tests/fixtures/precise_typescript_cases, the edges of the syntactic level,
// those of the precise level, the projects and the files the compiler could
// not resolve.

pub struct Case {
    pub name: &'static str,
    pub syntax: &'static [&'static str],
    pub precise: &'static [&'static str],
    /// (directory, module, packages, failed_packages)
    pub modules: &'static [(&'static str, &'static str, usize, &'static [&'static str])],
    pub warnings: &'static [&'static str],
}

pub const CASES: &[Case] = &[
    Case {
        name: "ctor",
        syntax: &[
            "a.js:13 Tree.plain -> Tree.constructor (a.js:2) exact syntax",
            "a.js:6 Tree.again -> Tree.constructor (a.js:2) exact syntax",
        ],
        precise: &[
            "a.js:13 Tree.plain -> Tree.constructor (a.js:2) exact compiler",
            "a.js:6 Tree.again -> Tree.constructor (a.js:2) exact syntax",
        ],
        modules: &[("", "", 1, &["a.js"])],
        warnings: &[
            "precise call graph: JavaScript/TypeScript project in .: 1 of 1 files have calls the TypeScript compiler cannot resolve, the first a.js, as when a value has no type or a package of node_modules is not there (node_modules is never read); those calls keep the links read from the syntax",
        ],
    },
    Case {
        name: "d10_decorators",
        syntax: &[
            "a.ts:4 - -> dec (a.ts:1) exact syntax",
            "a.ts:6 - -> init (a.ts:2) exact syntax",
            "b.js:4 S.method -> dec (b.js:1) exact syntax",
            "b.js:6 - -> init (b.js:2) exact syntax",
        ],
        precise: &[
            "a.ts:4 - -> dec (a.ts:1) exact syntax",
            "a.ts:6 - -> init (a.ts:2) exact compiler",
            "b.js:4 S.method -> dec (b.js:1) exact compiler",
            "b.js:6 - -> init (b.js:2) exact compiler",
        ],
        modules: &[("", "tsconfig.json", 2, &[])],
        warnings: &[],
    },
    Case {
        name: "d1_any",
        syntax: &[
            "a.ts:3 go -> load (lib.ts:2) exact syntax",
            "a.ts:4 f -> Job.run (lib.ts:3) possible syntax",
            "a.ts:6 h -> Job.run (lib.ts:3) possible syntax",
            "b.js:1 plain -> Job.run (lib.ts:3) possible syntax",
            "b.js:2 typed -> Job.run (lib.ts:3) likely syntax",
        ],
        precise: &[
            "a.ts:3 go -> load (lib.ts:2) exact compiler",
            "a.ts:4 f -> Job.run (lib.ts:3) possible syntax",
            "a.ts:6 h -> Job.run (lib.ts:3) possible syntax",
            "b.js:1 plain -> Job.run (lib.ts:3) possible syntax",
            "b.js:2 typed -> Job.run (lib.ts:3) exact compiler",
        ],
        modules: &[("", "", 3, &["a.ts", "b.js"])],
        warnings: &[
            "precise call graph: JavaScript/TypeScript project in .: 2 of 3 files have calls the TypeScript compiler cannot resolve, the first a.ts, as when a value has no type or a package of node_modules is not there (node_modules is never read); those calls keep the links read from the syntax",
        ],
    },
    Case {
        name: "d2_overload",
        syntax: &[
            "a.ts:12 useTop -> top (a.ts:11) exact syntax",
            "a.ts:14 useMulti -> Multi.m (a.ts:13) likely syntax",
            "a.ts:7 use -> Box.m (a.ts:2) possible syntax",
            "a.ts:7 use -> Box.m (a.ts:3) possible syntax",
            "a.ts:7 use -> Box.m (a.ts:4) possible syntax",
        ],
        precise: &[
            "a.ts:12 useTop -> top (a.ts:11) exact compiler",
            "a.ts:14 useMulti -> Multi.m (a.ts:13) exact compiler",
            "a.ts:7 use -> Box.m (a.ts:4) exact compiler",
        ],
        modules: &[("", "", 1, &[])],
        warnings: &[],
    },
    Case {
        name: "d3_structural",
        syntax: &[
            "a.ts:5 call -> I.run (a.ts:1) likely syntax",
            "a.ts:6 onClass -> A.run (a.ts:2) likely syntax",
        ],
        precise: &[
            "a.ts:5 call -> A.run (a.ts:2) likely compiler",
            "a.ts:5 call -> F.run (a.ts:13) likely compiler",
            "a.ts:5 call -> I.run (a.ts:1) exact compiler",
            "a.ts:6 onClass -> A.run (a.ts:2) exact compiler",
            "a.ts:6 onClass -> F.run (a.ts:13) likely compiler",
            "a.ts:9 onType -> C.go (a.ts:8) likely compiler",
            "a.ts:9 onType -> go (a.ts:7) exact compiler",
        ],
        modules: &[("", "", 1, &[])],
        warnings: &[],
    },
    Case {
        name: "d4_union",
        syntax: &[
            "a.ts:4 u -> A.run (a.ts:1) possible syntax",
            "a.ts:4 u -> B.run (a.ts:2) possible syntax",
            "a.ts:4 u -> C.run (a.ts:3) possible syntax",
            "a.ts:5 o -> A.run (a.ts:1) likely syntax",
            "a.ts:6 cast -> A.run (a.ts:1) possible syntax",
            "a.ts:6 cast -> B.run (a.ts:2) possible syntax",
            "a.ts:6 cast -> C.run (a.ts:3) possible syntax",
            "a.ts:7 nn -> A.run (a.ts:1) possible syntax",
            "a.ts:7 nn -> B.run (a.ts:2) possible syntax",
            "a.ts:7 nn -> C.run (a.ts:3) possible syntax",
        ],
        precise: &[
            "a.ts:4 u -> A.run (a.ts:1) likely compiler",
            "a.ts:4 u -> B.run (a.ts:2) likely compiler",
            "a.ts:5 o -> A.run (a.ts:1) exact compiler",
            "a.ts:6 cast -> A.run (a.ts:1) likely compiler",
            "a.ts:6 cast -> B.run (a.ts:2) likely compiler",
            "a.ts:7 nn -> A.run (a.ts:1) exact compiler",
            "a.ts:8 el -> A.run (a.ts:1) exact compiler",
        ],
        modules: &[("", "", 1, &[])],
        warnings: &[],
    },
    Case {
        name: "d5_merging",
        syntax: &[
            "a.ts:6 use -> K.extra (a.ts:4) likely syntax",
            "a.ts:6 use -> K.own (a.ts:3) likely syntax",
            "a.ts:6 use -> fn (a.ts:1) exact syntax",
            "usecjs.js:3 go -> one (cjs.js:1) exact syntax",
            "usecjs.js:3 go -> two (cjs.js:2) exact syntax",
            "useeq.ts:5 go -> def (def.ts:1) exact syntax",
            // Through `export *` and `export { original as renamed }`.
            "useeq.ts:5 go -> original (star.ts:2) exact syntax",
            "useeq.ts:5 go -> starred (star.ts:1) exact syntax",
            "usego.js:2 start -> go (usecjs.js:3) exact syntax",
            "usego.js:3 - -> start (usego.js:2) exact syntax",
        ],
        precise: &[
            "a.ts:6 use -> K.extra (a.ts:4) exact compiler",
            "a.ts:6 use -> K.own (a.ts:3) exact compiler",
            "a.ts:6 use -> fn (a.ts:1) exact compiler",
            "a.ts:6 use -> inner (a.ts:2) exact compiler",
            "usecjs.js:3 go -> one (cjs.js:1) exact compiler",
            "usecjs.js:3 go -> two (cjs.js:2) exact compiler",
            "useeq.ts:5 go -> def (def.ts:1) exact compiler",
            "useeq.ts:5 go -> only (eq.ts:1) exact compiler",
            "useeq.ts:5 go -> original (star.ts:2) exact compiler",
            "useeq.ts:5 go -> starred (star.ts:1) exact compiler",
            "usego.js:2 start -> go (usecjs.js:3) exact compiler",
            "usego.js:3 - -> start (usego.js:2) exact compiler",
        ],
        modules: &[("", "", 10, &[])],
        warnings: &[],
    },
    Case {
        name: "d6_dynamic",
        syntax: &[],
        precise: &["a.ts:5 g -> f (a.ts:1) likely compiler"],
        modules: &[("", "", 1, &[])],
        warnings: &[],
    },
    Case {
        name: "d7_jsx",
        syntax: &[],
        precise: &[
            "a.tsx:5 Page -> save (a.tsx:3) likely compiler",
            "b.jsx:3 List -> pick (b.jsx:2) likely compiler",
        ],
        modules: &[("", "", 2, &[])],
        warnings: &[],
    },
    Case {
        name: "d8_callbacks",
        syntax: &["a.ts:2 each -> cb (a.ts:1) exact syntax"],
        precise: &[
            "a.ts:11 viaTable -> b (a.ts:10) exact compiler",
            "a.ts:11 viaTable -> cb (a.ts:1) exact compiler",
            "a.ts:14 viaAlias -> cb (a.ts:1) exact compiler",
            "a.ts:3 withDefault -> cb (a.ts:1) likely compiler",
        ],
        modules: &[("", "", 1, &[])],
        warnings: &[],
    },
    Case {
        name: "d9_lines",
        syntax: &[
            "a.ts:1 a1 -> b1 (a.ts:1) exact syntax",
            "a.ts:2 c1 -> b1 (a.ts:1) exact syntax",
            "bad.ts:1 ok -> helper (bad.ts:2) exact syntax",
            "usebad.ts:2 z -> helper (bad.ts:2) exact syntax",
        ],
        precise: &[
            "a.ts:1 a1 -> b1 (a.ts:1) exact syntax",
            "a.ts:2 c1 -> b1 (a.ts:1) exact syntax",
            "bad.ts:1 ok -> helper (bad.ts:2) exact syntax",
            "usebad.ts:2 z -> helper (bad.ts:2) exact syntax",
        ],
        modules: &[("", "", 3, &["bad.ts"])],
        warnings: &[
            "precise call graph: JavaScript/TypeScript project in .: 1 of 3 files have calls the TypeScript compiler cannot resolve, the first bad.ts, as when a value has no type or a package of node_modules is not there (node_modules is never read); those calls keep the links read from the syntax",
        ],
    },
    Case {
        name: "dts",
        syntax: &[
            "use.ts:2 go -> run (lib.js:1) exact syntax",
            "use.ts:3 make -> Kit.constructor (lib.js:3) exact syntax",
            "use.ts:3 make -> Kit.open (lib.d.ts:3) possible syntax",
            "use.ts:3 make -> Kit.open (lib.js:3) possible syntax",
        ],
        precise: &[
            "use.ts:2 go -> run (lib.js:1) exact syntax",
            "use.ts:3 make -> Kit.constructor (lib.js:3) exact syntax",
            "use.ts:3 make -> Kit.open (lib.d.ts:3) exact compiler",
            "use.ts:3 make -> Kit.open (lib.js:3) possible syntax",
        ],
        modules: &[("", "", 3, &[])],
        warnings: &[],
    },
    Case {
        name: "enc",
        syntax: &[
            "bom/near.ts:5 near -> far (bom/far.ts:4) exact syntax",
            "cr/near.ts:5 near -> far (cr/far.ts:4) exact syntax",
            "crlf/near.ts:5 near -> far (crlf/far.ts:4) exact syntax",
            "u16/near.ts:5 near -> far (u16/far.ts:4) exact syntax",
        ],
        precise: &[
            "bom/near.ts:5 near -> far (bom/far.ts:4) exact compiler",
            "cr/near.ts:5 near -> far (cr/far.ts:4) exact compiler",
            "crlf/near.ts:5 near -> far (crlf/far.ts:4) exact compiler",
            "u16/near.ts:5 near -> far (u16/far.ts:4) exact compiler",
        ],
        modules: &[("", "", 8, &[])],
        warnings: &[],
    },
    Case {
        name: "flow",
        syntax: &[
            "main.ts:10 main -> Box.grow (box.ts:6) likely syntax",
            "main.ts:7 main -> Box.constructor (box.ts:3) exact syntax",
            "main.ts:8 main -> start (box.ts:13) exact syntax",
            // Through `export { format as fmt }` of `index.ts`.
            "main.ts:9 main -> format (box.ts:10) exact syntax",
        ],
        precise: &[
            "main.ts:10 main -> Box.grow (box.ts:6) exact compiler",
            "main.ts:7 main -> Box.constructor (box.ts:3) exact compiler",
            "main.ts:8 main -> start (box.ts:13) exact compiler",
            "main.ts:9 main -> format (box.ts:10) exact compiler",
            // `export * as kit` is followed by the compiler only.
            "main.ts:9 main -> measure (box.ts:16) exact compiler",
        ],
        modules: &[("", "", 3, &[])],
        warnings: &[],
    },
    Case {
        name: "groups",
        syntax: &[
            "a/x.ts:3 x -> y (b/y.ts:1) exact syntax",
            "loose.js:2 - -> l (loose.js:1) exact syntax",
        ],
        precise: &[
            "a/x.ts:3 x -> y (b/y.ts:1) exact compiler",
            "a/x.ts:3 x -> z (b/z.ts:1) exact compiler",
            "loose.js:2 - -> l (loose.js:1) exact compiler",
        ],
        modules: &[
            ("", "", 1, &[]),
            ("a", "tsconfig.json", 1, &[]),
            ("b", "tsconfig.json", 2, &[]),
        ],
        warnings: &[],
    },
    Case {
        name: "jsonly",
        syntax: &[
            "a.js:2 a -> b (b.js:1) exact syntax",
            "c.mjs:2 c -> b (b.js:1) exact syntax",
            "d.cjs:2 - -> b (b.js:1) exact syntax",
        ],
        precise: &[
            "a.js:2 a -> b (b.js:1) exact compiler",
            "c.mjs:2 c -> b (b.js:1) exact compiler",
            "d.cjs:2 - -> b (b.js:1) exact compiler",
        ],
        modules: &[("", "", 4, &[])],
        warnings: &[],
    },
    Case {
        name: "sloppy",
        syntax: &[
            "a.js:5 main -> helper (a.js:2) exact syntax",
            "a.js:7 main -> dup (a.js:3) exact syntax",
            "a.js:9 - -> main (a.js:4) exact syntax",
            "b.ts:2 f -> g (b.ts:1) exact syntax",
            "b.ts:3 - -> f (b.ts:2) exact syntax",
            "flow.js:2 typed -> other (flow.js:3) exact syntax",
        ],
        precise: &[
            "a.js:5 main -> helper (a.js:2) exact syntax",
            "a.js:7 main -> dup (a.js:3) exact syntax",
            "a.js:9 - -> main (a.js:4) exact syntax",
            "b.ts:2 f -> g (b.ts:1) exact compiler",
            "b.ts:3 - -> f (b.ts:2) exact compiler",
            "flow.js:2 typed -> other (flow.js:3) exact syntax",
        ],
        modules: &[("", "", 3, &["a.js", "flow.js"])],
        warnings: &[
            "precise call graph: JavaScript/TypeScript project in .: 2 of 3 files have calls the TypeScript compiler cannot resolve, the first a.js, as when a value has no type or a package of node_modules is not there (node_modules is never read); those calls keep the links read from the syntax",
        ],
    },
    Case {
        name: "vite",
        syntax: &[],
        precise: &[
            "src/app.ts:3 app -> other (src/lib/other.ts:1) exact compiler",
            "src/app.ts:3 app -> util (src/lib/util.ts:1) exact compiler",
        ],
        modules: &[("", "tsconfig.json", 3, &[])],
        warnings: &[],
    },
];
