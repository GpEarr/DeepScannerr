# SPDX licence data

These files are compiled into the executable, so licences are recognised
without any network access.

| File | Content |
|---|---|
| `licenses.tsv` | Every SPDX licence: identifier, deprecated flag (0 or 1), name |
| `exceptions.txt` | Every SPDX licence exception identifier |
| `text/<ID>.txt` | The reference text of the licences recognised from a licence file |

Source: <https://github.com/spdx/license-list-data>, `main` branch, licence
list version `4103e93`, released 2026-11-25. `licenses.tsv` and
`exceptions.txt` are generated from `json/licenses.json` and
`json/exceptions.json`; the files under `text/` are copied unchanged.

To recognise more licences from their text, copy more files from the `text/`
directory of that repository and add their identifiers to the list in
`src/licenses/text.rs`.
