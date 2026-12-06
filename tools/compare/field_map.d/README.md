Field-map fragments. Each lane adds one new file `<family>.json` here: a JSON list of
field_map.json entries (region, offset, type, name, role, confidence, evidence[, stride]).
Never edit field_map.json by hand. The controller runs `python3 tools/compare/fm_merge.py`
after an account lands; it folds the fragments into both copies (an entry replaces the
existing one at the same region+offset when that is `unk_*` or has the same name; any other
name at that offset is a conflict and the merge fails, writing nothing). A name may be used
at one offset only (the engine looks fields up by name). To rename a field your fragment
introduced and a merge already folded in, add `"renames": "<the current name>"` to the
entry; it is dropped from the output.
