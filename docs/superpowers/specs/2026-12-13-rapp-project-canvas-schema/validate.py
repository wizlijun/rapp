#!/usr/bin/env python3
"""Check the examples against the schemas. Usage: python3 validate.py   (needs jsonschema and pyyaml)"""
import json, sys, pathlib
import jsonschema, yaml

here = pathlib.Path(__file__).parent
load = lambda name: json.loads((here / name).read_text(encoding="utf-8"))
record, canvas, template, patch = (load(n) for n in ("record.schema.json", "canvas.schema.json", "template.schema.json", "patch.schema.json"))
for s in (record, canvas, template, patch):
    jsonschema.Draft7Validator.check_schema(s)
V = jsonschema.Draft7Validator
node = {"$ref": "#/definitions/node", "definitions": canvas["definitions"]}
edge = {"$ref": "#/definitions/edge", "definitions": canvas["definitions"]}
bad = 0

def check(what, validator, value, expect_ok=True):
    global bad
    errors = list(validator.iter_errors(value))
    ok = not errors
    if ok != expect_ok:
        bad += 1
        print("FAIL", what, "" if ok else errors[0].message[:120])
    else:
        print("ok  ", what, "" if expect_ok else "(refused, as it should be)")

records = {}
for i, line in enumerate((here / "examples/records.ndjson").read_text(encoding="utf-8").splitlines(), 1):
    r = json.loads(line)
    check(f"records.ndjson:{i}", V(record), r)
    records[r["id"]] = r
for i, line in enumerate((here / "examples/bad-records.ndjson").read_text(encoding="utf-8").splitlines(), 1):
    check(f"bad-records.ndjson:{i}", V(record), json.loads(line), expect_ok=False)

for name in ("examples/progress.canvas", "examples/progress.scene.canvas", "examples/roundtable.canvas"):
    check(name, V(canvas), load(name))
scene = load("examples/progress.scene.canvas")
ids = {n["id"] for n in scene["nodes"]}
for n in scene["nodes"]:
    ext = n.get("rapp", {})
    if ext.get("role") in ("lane", "card", "diagram") and ext["frame"] not in ids:
        bad += 1; print("FAIL scene: no frame", ext["frame"], "for", n["id"])
    if ext.get("role") == "card":
        r = records.get(ext["record"])
        if r is None or r.get("key") != ext.get("key") or r["title"] != ext["data"]["title"]:
            bad += 1; print("FAIL scene: card does not match its record", n["id"])
for e in scene["edges"]:
    if e["fromNode"] not in ids or e["toNode"] not in ids:
        bad += 1; print("FAIL scene: edge end missing", e["id"])
print("ok   scene: every card matches its record, every lane, card and edge has its ends")

p = load("examples/patch.json")
check("examples/patch.json", V(patch), p)
for n in p.get("upsert", {}).get("nodes", []):
    check(f"patch node {n['id']}", V(node), n)
for e in p.get("upsert", {}).get("edges", []):
    check(f"patch edge {e['id']}", V(edge), e)

for path in sorted((here / "templates").glob("*.yaml")) + [here / "examples/burndown.template.yaml"]:
    t = yaml.safe_load(path.read_text(encoding="utf-8"))
    check(str(path.relative_to(here)), V(template), t)
    if path.parent.name == "templates" and t.get("id") != path.stem:
        bad += 1; print("FAIL template id is not its file name", path.name)

api = yaml.safe_load((here / "gather.openapi.yaml").read_text(encoding="utf-8"))
print("ok   gather.openapi.yaml parses;", len(api["paths"]), "paths")
sys.exit(1 if bad else 0)
