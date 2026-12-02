"""Tests for rapprelay-admin: python3 -m unittest discover -s tools/rapprelay-admin"""

import importlib.machinery
import importlib.util
import json
import os
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
VECTORS = os.path.join(HERE, "..", "..", "rust", "relay", "api", "samples", "vectors.json")


def load_cli():
    loader = importlib.machinery.SourceFileLoader("rapprelay_admin", os.path.join(HERE, "rapprelay-admin"))
    spec = importlib.util.spec_from_loader("rapprelay_admin", loader)
    mod = importlib.util.module_from_spec(spec)
    loader.exec_module(mod)
    return mod


cli = load_cli()


class Vectors(unittest.TestCase):
    def setUp(self):
        with open(VECTORS) as f:
            self.v = json.load(f)

    def test_user_ids(self):
        self.assertGreaterEqual(len(self.v["user_id"]), 6)
        for t in self.v["user_id"]:
            self.assertEqual(cli.normalize_email(t["email"]), t["normalized"])
            self.assertEqual(cli.user_id(bytes.fromhex(t["relay_fp"]), t["email"]), t["user_id"])

    def test_activation_codes(self):
        for t in self.v["activation"]:
            code = bytes.fromhex(t["code"])
            self.assertEqual(cli.b32(code), t["code_b32"])
            self.assertEqual(cli.from_code(code), (t["id"], t["seal"]))

    def test_same_email_any_case_or_spaces_is_one_id(self):
        fp = bytes(range(32))
        self.assertEqual(cli.user_id(fp, " A@B.C\t"), cli.user_id(fp, "a@b.c"))
        self.assertNotEqual(cli.user_id(fp, "a@b.c"), cli.user_id(bytes(32), "a@b.c"))


if __name__ == "__main__":
    unittest.main()
