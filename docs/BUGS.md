<!--
File: BUGS.md
Description: Log of bugs and gotchas found in the Cloudflare D1 plugin, internal and external.
Author: Jose-Jorge HERNANDEZ
Company: Parlee Conseiller, Inc.
Date: 2026-12-29
Last edit date: 2026-12-29
Version: 1.0.0
-->

# Bugs and gotchas

- [Internal] **Row edits and deletes always failed** — Symptom: "pk_col is required" when saving an edit or deleting a row. Root cause: Tabularis replaced `pk_col` / `pk_val` with `pk_map` in v0.13.4 and the handlers were never updated; no test covered the request shape. Fix: read `pk_map`, keep the old pair as a fallback (v1.0.2). File: `src/handlers/crud.rs`.
- [External] **Tabularis plugin guide documents the old key format** — Symptom: `PLUGIN_GUIDE.md` still shows `pk_col` / `pk_val` for `update_record` and `delete_record` (seen in v0.38.0). Root cause: the guide was not updated with the host. Workaround: treat the host's `src-tauri/src/plugins/driver.rs` as the reference. File: `src/handlers/crud.rs`.
- [Internal] **Composite foreign keys shown as several keys** — Symptom: one entry per column. Root cause: the generated name included the column position. Fix: name by constraint id and send `seq_in_fk` (v1.0.2). File: `src/handlers/metadata.rs`.
- [Internal] **Add foreign key offered but always failing** — Symptom: the action returned an error. Root cause: `create_foreign_keys` was declared `true`. Fix: declare `false` (v1.0.2). File: `.tabularium`, `manifest.json`.
