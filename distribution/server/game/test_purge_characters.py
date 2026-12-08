#!/usr/bin/env python3
"""Tests of purge-characters.py on a database built from the server's own migrations, with
characters laid out as server/src/persistence/character/mod.rs creates them.

    python3 distribution/server/game/test_purge_characters.py
"""
import json
import os
import pathlib
import re
import shutil
import sqlite3
import subprocess
import sys
import tempfile
import unittest

HERE = pathlib.Path(__file__).resolve().parent
ROOT = HERE.parents[2]
SCRIPT = HERE / "purge-characters.py"
MIGRATIONS = ROOT / "server/src/migrations"


def new_entity(db):
    return db.execute("INSERT INTO entity DEFAULT VALUES").lastrowid


def add_item(db, parent, definition, position, item_id=None):
    item_id = item_id or new_entity(db)
    db.execute("INSERT INTO item (item_id, parent_container_item_id, item_definition_id, stack_size, position)"
               " VALUES (?, ?, ?, 1, ?)", (item_id, parent, definition, position))
    return item_id


def add_character(db, player, alias, with_pet=False):
    """Like create_character(): pseudo-containers, body, skill groups, ability sets; plus items."""
    char = new_entity(db)
    add_item(db, 1, "veloren.core.pseudo_containers.character", str(char), item_id=char)
    inv = add_item(db, char, "veloren.core.pseudo_containers.inventory", "inventory")
    loadout = add_item(db, char, "veloren.core.pseudo_containers.loadout", "loadout")
    add_item(db, char, "veloren.core.pseudo_containers.overflow_items", "overflow_items")
    add_item(db, char, "veloren.core.pseudo_containers.recipe_book", "recipe_book")
    for slot in range(3):
        add_item(db, inv, "common.items.food.apple", f"slot{slot}")
    bag = add_item(db, loadout, "common.items.armor.misc.bag.tiny_leather_pouch", "bag1")
    add_item(db, bag, "common.items.crafting_ing.stones", "slot0")      # an item inside a bag
    db.execute("INSERT INTO body (body_id, variant, body_data) VALUES (?, 'humanoid', '{}')", (char,))
    db.execute("INSERT INTO character (character_id, player_uuid, alias, waypoint) VALUES (?, ?, ?, NULL)",
               (char, player, alias))
    for kind in ("General", "Weapon Sword"):
        db.execute("INSERT INTO skill_group VALUES (?, ?, 10, 5, '[]', x'00')", (char, kind))
    db.execute("INSERT INTO ability_set VALUES (?, '[]')", (char,))
    if with_pet:
        pet = new_entity(db)
        db.execute("INSERT INTO body (body_id, variant, body_data) VALUES (?, 'quadruped_small', '{}')", (pet,))
        db.execute("INSERT INTO pet VALUES (?, ?, 'Rex')", (pet, char))
    return char


class Purge(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.mkdtemp()
        self.path = os.path.join(self.dir, "db.sqlite")
        db = sqlite3.connect(self.path)
        db.execute("PRAGMA journal_mode = WAL")      # as the server runs it
        files = sorted(MIGRATIONS.glob("V*__*.sql"), key=lambda p: int(re.match(r"V(\d+)__", p.name)[1]))
        for f in files:
            db.executescript(f.read_text())
        db.execute("CREATE TABLE refinery_schema_history (version int4 PRIMARY KEY, name VARCHAR(255),"
                   " applied_on VARCHAR(255), checksum VARCHAR(255))")
        db.executemany("INSERT INTO refinery_schema_history VALUES (?, ?, 'x', 'c')",
                       [(int(re.match(r"V(\d+)__", f.name)[1]), f.stem) for f in files])
        add_character(db, "uuid-a", "Ann", with_pet=True)
        add_character(db, "uuid-a", "Bo")
        add_character(db, "uuid-b", "Cy")
        # A real database keeps the highest entity id here (AUTOINCREMENT); the migrations replayed
        # in one go leave the row out, so put it in as the server's database has it
        db.execute("DELETE FROM sqlite_sequence WHERE name = 'entity'")
        db.execute("INSERT INTO sqlite_sequence VALUES ('entity', (SELECT MAX(entity_id) FROM entity))")
        db.commit()
        self.seq = db.execute("SELECT seq FROM sqlite_sequence WHERE name = 'entity'").fetchone()[0]
        db.close()

    def tearDown(self):
        shutil.rmtree(self.dir)

    def run_purge(self, *args):
        return subprocess.run([sys.executable, "-I", str(SCRIPT), self.path, *args],
                              capture_output=True, text=True)

    def count(self, table, path=None):
        db = sqlite3.connect(path or self.path)
        try:
            return db.execute(f'SELECT COUNT(*) FROM "{table}"').fetchone()[0]
        finally:
            db.close()

    def test_purge_removes_characters_and_keeps_the_rest(self):
        items_before = self.count("item")
        r = self.run_purge("--backup-dir", os.path.join(self.dir, "b"), "--yes",
                           "--report", os.path.join(self.dir, "r.json"))
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertIn("RESULT: PASS", r.stdout)
        for t in ("character", "body", "pet", "skill_group", "ability_set"):
            self.assertEqual(self.count(t), 0, t)
        self.assertEqual(self.count("item"), 1)            # only the world container
        self.assertEqual(self.count("entity"), 1)
        self.assertEqual(self.count("refinery_schema_history"), 71)
        db = sqlite3.connect(self.path)
        self.assertEqual(db.execute("SELECT seq FROM sqlite_sequence WHERE name = 'entity'").fetchone()[0], self.seq)
        # a new character gets a fresh id, as the server would allocate it
        self.assertGreater(new_entity(db), self.seq)
        db.close()
        backups = os.listdir(os.path.join(self.dir, "b"))
        self.assertEqual(len(backups), 1)
        b = os.path.join(self.dir, "b", backups[0])
        self.assertEqual(os.stat(b).st_mode & 0o777, 0o600)
        self.assertEqual(self.count("character", b), 3)
        self.assertEqual(self.count("item", b), items_before)
        # the report counts what was deleted
        report = json.load(open(os.path.join(self.dir, "r.json")))
        self.assertEqual(report["deleted"]["item"], items_before - 1)
        self.assertEqual(report["deleted"]["character"], 3)

    def test_dry_run_changes_nothing(self):
        r = self.run_purge("--dry-run")
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertIn("would delete", r.stdout)
        self.assertEqual(self.count("character"), 3)

    def test_refuses_while_the_database_is_open(self):
        db = sqlite3.connect(self.path)
        db.execute("SELECT 1 FROM character").fetchall()
        r = self.run_purge("--backup-dir", os.path.join(self.dir, "b"), "--yes")
        db.close()
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("stop the game server", r.stderr)
        self.assertEqual(self.count("character"), 3)

    def test_unexpected_rows_roll_back(self):
        db = sqlite3.connect(self.path)
        add_item(db, 1, "common.items.weapons.sword.starter", "lying-in-the-world")
        db.commit()
        db.close()
        r = self.run_purge("--backup-dir", os.path.join(self.dir, "b"), "--yes")
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("rolled back", r.stderr)
        self.assertEqual(self.count("character"), 3)

    def test_needs_a_backup_dir(self):
        r = self.run_purge("--yes")
        self.assertNotEqual(r.returncode, 0)
        self.assertEqual(self.count("character"), 3)


if __name__ == "__main__":
    unittest.main(verbosity=2)
