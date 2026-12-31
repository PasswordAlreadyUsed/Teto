# The databases inside the program

Both files are embedded by `crates/teto/build.rs`, so the first start needs no download. The
program then looks for a newer version once a day.

| File | Source | Licence |
|---|---|---|
| `anime-offline-database.json.zst` | [manami-project/anime-offline-database](https://github.com/manami-project/anime-offline-database), release 2026-27, unmodified | [ODbL 1.0](https://opendatacommons.org/licenses/odbl/1-0/), contents under [DbCL 1.0](https://opendatacommons.org/licenses/dbcl/1-0/) |
| `anime-relations.txt` | [erengy/anime-relations](https://github.com/erengy/anime-relations), unmodified | public domain (CC0) |

To take newer ones before a release, from the project root:

```sh
curl -L -o assets/data/anime-offline-database.json.zst https://github.com/manami-project/anime-offline-database/releases/latest/download/anime-offline-database-minified.json.zst
curl -L -o assets/data/anime-relations.txt https://raw.githubusercontent.com/erengy/anime-relations/master/anime-relations.txt
```
