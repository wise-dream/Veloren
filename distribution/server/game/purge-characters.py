#!/usr/bin/env python3
"""Delete every character of a Veldria game server, with all data that belongs to them.

    purge-characters.py DB --backup-dir DIR [--dry-run] [--yes] [--report FILE]

DB is the server's character database (userdata/server/saves/db.sqlite). The game server must be
stopped: the script refuses to run while any process has the database open.

What goes: characters and everything hanging off them, as the server's own delete_character()
removes them (server/src/persistence/character/mod.rs): body, all items (inventory, equipment,
overflow, recipe book: the whole tree under the character's pseudo-container), skill groups
(skills and experience), ability sets, waypoint, pets with their bodies. Plus the empty
`entity` rows of everything deleted, and the leftover `_*_bak` tables of old migrations.

What stays: the world pseudo-container (item 1), the migration history, `sqlite_sequence` (so
ids of deleted entities are never handed out again), and everything outside this database:
the world (rtsim, map), the server settings, admins, bans, the login server and its accounts.

Steps:
  1. checks: the database is closed, `PRAGMA integrity_check` passes;
  2. backup with SQLite's backup API to DIR/db-<time>-before-purge.sqlite (mode 600), then the
     backup itself is checked: integrity, the same number of rows in every table;
  3. all deletes in one transaction; before COMMIT: no characters, bodies, pets, skill groups or
     ability sets left, only the world container among the items, no item whose parent is
     missing, no unreferenced entity, `PRAGMA foreign_key_check` empty. Anything unexpected ->
     ROLLBACK, the database is untouched;
  4. VACUUM, so the deleted data does not linger in free pages, and a WAL checkpoint;
  5. checks again on the result, the files get back the owner of the database.

--dry-run does steps 1 and 3 and rolls back: it shows what would be deleted and that the result
would pass the checks, without a backup and without changing anything.
Exit code 0 only if everything passed. The report (JSON) lists the row counts before and after.
"""
import argparse
import datetime
import json
import os
import sqlite3
import sys

# Tables whose rows all belong to characters. The order respects the foreign keys.
CHARACTER_TABLES = ["skill_group", "ability_set", "pet", "character", "body"]
WORLD_CONTAINER = 1


def fail(msg):
    print(f"FAIL  {msg}", file=sys.stderr)
    sys.exit(1)


def ok(msg):
    print(f"ok    {msg}")


def holders(path):
    """PIDs that have the file open (also inside containers: compared by inode)."""
    st = os.stat(path)
    key = (st.st_dev, st.st_ino)
    found = []
    for pid in filter(str.isdigit, os.listdir("/proc")):
        fd_dir = f"/proc/{pid}/fd"
        try:
            fds = os.listdir(fd_dir)
        except OSError:
            continue
        for fd in fds:
            try:
                s = os.stat(f"{fd_dir}/{fd}")
            except OSError:
                continue
            if (s.st_dev, s.st_ino) == key:
                found.append(int(pid))
                break
    return found


def tables(db):
    return [r[0] for r in db.execute(
        "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name")]


def counts(db):
    return {t: db.execute(f'SELECT COUNT(*) FROM "{t}"').fetchone()[0] for t in tables(db)}


def integrity(db):
    return [r[0] for r in db.execute("PRAGMA integrity_check")]


def fk_problems(db):
    return db.execute("PRAGMA foreign_key_check").fetchall()


def orphans(db):
    """Rows that point at nothing, or that nothing points at. All must be 0 after the purge."""
    q = {
        "items whose parent container is missing":
            "SELECT COUNT(*) FROM item i WHERE NOT EXISTS "
            "(SELECT 1 FROM item p WHERE p.item_id = i.parent_container_item_id)",
        "items other than the world container":
            f"SELECT COUNT(*) FROM item WHERE item_id != {WORLD_CONTAINER}",
        "entities no table refers to":
            "SELECT COUNT(*) FROM entity e WHERE "
            "NOT EXISTS (SELECT 1 FROM item WHERE item_id = e.entity_id) AND "
            "NOT EXISTS (SELECT 1 FROM body WHERE body_id = e.entity_id) AND "
            "NOT EXISTS (SELECT 1 FROM pet WHERE pet_id = e.entity_id) AND "
            "NOT EXISTS (SELECT 1 FROM skill_group WHERE entity_id = e.entity_id)",
    }
    q.update({f"rows in {t}": f'SELECT COUNT(*) FROM "{t}"' for t in CHARACTER_TABLES})
    return {name: db.execute(sql).fetchone()[0] for name, sql in q.items()}


def purge(db):
    """All deletes; the caller owns the transaction. Returns the number of rows per step."""
    done = {}
    chars = [r[0] for r in db.execute("SELECT character_id FROM character")]
    pets = [r[0] for r in db.execute("SELECT pet_id FROM pet")]
    db.execute("CREATE TEMP TABLE purge_chars (id INTEGER PRIMARY KEY)")
    db.execute("CREATE TEMP TABLE purge_pets (id INTEGER PRIMARY KEY)")
    db.executemany("INSERT INTO purge_chars VALUES (?)", [(c,) for c in chars])
    db.executemany("INSERT INTO purge_pets VALUES (?)", [(p,) for p in pets])
    done["characters"] = len(chars)
    done["pets"] = len(pets)
    done["skill_group"] = db.execute(
        "DELETE FROM skill_group WHERE entity_id IN (SELECT id FROM purge_chars)").rowcount
    done["ability_set"] = db.execute(
        "DELETE FROM ability_set WHERE entity_id IN (SELECT id FROM purge_chars)").rowcount
    done["pet"] = db.execute("DELETE FROM pet WHERE pet_id IN (SELECT id FROM purge_pets)").rowcount
    done["character"] = db.execute(
        "DELETE FROM character WHERE character_id IN (SELECT id FROM purge_chars)").rowcount
    done["body"] = db.execute(
        "DELETE FROM body WHERE body_id IN (SELECT id FROM purge_chars UNION SELECT id FROM purge_pets)"
    ).rowcount
    # Every item of a character lives in the tree under its pseudo-container (item_id = character id)
    db.execute("""
        WITH RECURSIVE tree(item_id) AS (
            SELECT item_id FROM item WHERE item_id IN (SELECT id FROM purge_chars)
            UNION
            SELECT item.item_id FROM item JOIN tree ON item.parent_container_item_id = tree.item_id
            WHERE item.item_id != item.parent_container_item_id
        )
        DELETE FROM item WHERE item_id IN (SELECT item_id FROM tree)""")
    # rowcount is -1 for a statement that starts with WITH: ask SQLite
    done["item"] = db.execute("SELECT changes()").fetchone()[0]
    # Ids of deleted things: the rows only reserve the id, sqlite_sequence keeps it from coming back
    done["entity"] = db.execute("""
        DELETE FROM entity WHERE
            NOT EXISTS (SELECT 1 FROM item WHERE item_id = entity.entity_id) AND
            NOT EXISTS (SELECT 1 FROM body WHERE body_id = entity.entity_id) AND
            NOT EXISTS (SELECT 1 FROM pet WHERE pet_id = entity.entity_id) AND
            NOT EXISTS (SELECT 1 FROM skill_group WHERE entity_id = entity.entity_id)""").rowcount
    for t in tables(db):
        if t.startswith("_") and t.endswith("_bak"):
            done[t] = db.execute(f'DELETE FROM "{t}"').rowcount
    return done


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("db")
    ap.add_argument("--backup-dir")
    ap.add_argument("--dry-run", action="store_true")
    ap.add_argument("--yes", action="store_true", help="do not ask")
    ap.add_argument("--report")
    a = ap.parse_args()
    if not a.dry_run and not a.backup_dir:
        ap.error("--backup-dir is required (only --dry-run works without a backup)")

    path = os.path.realpath(a.db)
    if not os.path.isfile(path):
        fail(f"no database at {path}")
    for f in (path, path + "-wal"):
        if os.path.exists(f) and holders(f):
            fail(f"{f} is open (PID {', '.join(map(str, holders(f)))}): stop the game server first")
    ok("the database is closed: no game server is running on it")
    owner = os.stat(path)

    db = sqlite3.connect(path, isolation_level=None)
    db.execute("PRAGMA foreign_keys = ON")
    if integrity(db) != ["ok"]:
        fail(f"integrity_check before the purge: {integrity(db)[:5]}")
    ok("integrity_check before the purge")
    before = counts(db)
    schema_before = db.execute("SELECT version, checksum FROM refinery_schema_history ORDER BY version").fetchall()
    seq_before = dict(db.execute("SELECT name, seq FROM sqlite_sequence").fetchall())
    world_sql = f"SELECT COUNT(*) FROM item WHERE item_id = {WORLD_CONTAINER}"
    world_before = db.execute(world_sql).fetchone()[0]
    print(f"      before: {before.get('character', 0)} characters, {before.get('item', 0)} items, "
          f"{before.get('pet', 0)} pets, {before.get('entity', 0)} entities")

    backup = None
    if not a.dry_run:
        if not a.yes:
            answer = input(f"Delete all {before.get('character', 0)} characters in {path}? Type 'purge': ")
            if answer.strip() != "purge":
                fail("not confirmed")
        os.makedirs(a.backup_dir, mode=0o700, exist_ok=True)
        stamp = datetime.datetime.now(datetime.timezone.utc).strftime("%Y%m%dT%H%M%SZ")
        backup = os.path.join(a.backup_dir, f"db-{stamp}-before-purge.sqlite")
        fd = os.open(backup, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
        os.close(fd)
        dst = sqlite3.connect(backup)
        db.backup(dst)
        if integrity(dst) != ["ok"] or counts(dst) != before:
            fail(f"the backup {backup} does not match the database")
        dst.close()
        ok(f"backup: {backup} ({os.path.getsize(backup)} bytes, same rows, integrity ok)")

    db.execute("BEGIN IMMEDIATE")
    try:
        done = purge(db)
        left = orphans(db)
        fk = fk_problems(db)
        if any(left.values()) or fk:
            bad = {k: v for k, v in left.items() if v}
            raise RuntimeError(f"unexpected rows after the deletes: {bad}, foreign keys: {fk[:5]}")
        if a.dry_run:
            db.execute("ROLLBACK")
            ok(f"dry run, rolled back; would delete: {done}")
            return
        db.execute("COMMIT")
    except Exception as e:
        db.execute("ROLLBACK")
        fail(f"{e}; rolled back, nothing changed")
    ok(f"deleted in one transaction: {done}")

    db.execute("VACUUM")
    db.execute("PRAGMA wal_checkpoint(TRUNCATE)")
    after = counts(db)
    checks = {
        "integrity_check": integrity(db) == ["ok"],
        "foreign_key_check empty": not fk_problems(db),
        "no orphans, no character data": not any(orphans(db).values()),
        "migrations unchanged": db.execute(
            "SELECT version, checksum FROM refinery_schema_history ORDER BY version").fetchall() == schema_before,
        "sqlite_sequence kept (no id reuse)": dict(db.execute("SELECT name, seq FROM sqlite_sequence").fetchall()) == seq_before,
        "world container kept": db.execute(world_sql).fetchone()[0] == world_before,
    }
    db.close()
    for f in (path, path + "-wal", path + "-shm"):
        if os.path.exists(f):
            os.chown(f, owner.st_uid, owner.st_gid)
    for name, good in checks.items():
        (ok if good else lambda m: print(f"FAIL  {m}"))(name)
    print(f"      after: {after.get('character', 0)} characters, {after.get('item', 0)} items, "
          f"{after.get('entity', 0)} entities")
    if a.report:
        with open(a.report, "w") as f:
            json.dump({"database": path, "backup": backup, "deleted": done, "before": before,
                       "after": after, "checks": checks}, f, indent=1)
    if not all(checks.values()):
        sys.exit(1)
    print("RESULT: PASS")


if __name__ == "__main__":
    main()
