import json
import os
import sqlite3
import tempfile
import threading
import unittest
from pathlib import Path
from unittest.mock import patch

import classroom_server as fixture
from server.classroom import ApiError, Classroom, Passwords, configured_users, load_management, serve
from server.users import Users


class OwnershipTest(unittest.TestCase):
    request = fixture.ClassroomTest.request

    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        root = Path(directory.name)
        self.db_path = root / "users.db"
        self.users = Users(self.db_path)
        self.addCleanup(self.users.close)
        self.alice = self.users.create("teacher", "001", "甲老师")
        self.bob = self.users.create("teacher", "002", "乙老师")
        self.passwords = Passwords(root / "passwords.db")
        self.addCleanup(self.passwords.close)
        self.web = fixture.WebFixture()
        app = Classroom(self.web, self.passwords, self.users)
        self.server = serve(("127.0.0.1", 0), app, fixture.TOKEN)
        self.addCleanup(self.server.server_close)
        thread = threading.Thread(target=self.server.serve_forever, args=(0.01,))
        thread.start()
        self.addCleanup(thread.join)
        self.addCleanup(self.server.shutdown)

    def create(self, token, password=None):
        if password:
            result = self.request("POST", "/courses/protected", {"password": password}, token)
        else:
            result = self.request("POST", "/courses", token=token)
        self.assertEqual(result[0], 200)
        return result[1]

    def test_teacher_session_is_scoped_and_revocable(self):
        uid = self.alice["id"]
        self.users.set_password(uid, "teacher-pass")
        credentials = {"number": "001", "password": "teacher-pass"}

        def login():
            status, data = self.request("POST", "/teacher/login", credentials)
            self.assertEqual(status, 200)
            self.assertRegex(data["token"], r"^[0-9a-f]{64}$")
            return data["token"]

        session = login()
        course = self.create(session)
        other = self.create(self.bob["token"])
        self.assertEqual(self.request("GET", "/courses", token=session)[1], {"courses": [course["code"]]})
        self.assertEqual(self.request("POST", "/teach", course, session)[0], 200)
        self.assertEqual(self.request("POST", "/close", other, session)[0], 403)
        self.assertEqual(self.request("POST", "/teacher/logout", {}, session), (200, {}))
        self.assertEqual(self.request("GET", "/courses", token=session)[0], 401)

        session = login()
        self.users.set_enabled(uid, False)
        self.users.set_enabled(uid, True)
        self.assertEqual(self.request("GET", "/courses", token=session)[0], 401)
        session = login()
        self.users.set_password(uid, "replacement")
        self.assertEqual(self.request("GET", "/courses", token=session)[0], 401)
        self.assertEqual(self.request("POST", "/teacher/login", credentials)[0], 401)
        credentials["password"] = "replacement"
        self.assertEqual(self.request("POST", "/close", course, login())[0], 200)

    def test_management_is_scoped_to_one_teachers_mobile_session(self):
        profile = {"network": "private", "key": "private-test-key", "cidr": "10.44.77.0/24",
                   "relay": "tcp://127.0.0.1:11010"}
        path = self.db_path.with_name("management.json")
        path.write_text(json.dumps(dict(profile, teacher_number="001", ipv4="10.44.77.2/24")))
        path.chmod(0o644)
        with self.assertRaises(SystemExit):
            load_management(path, self.users)
        path.chmod(0o600)
        for bad in ({"cidr": "8.8.8.0/24"}, {"cidr": "10.44.77.1/24"}, {"relay": "udp://127.0.0.1:11010"}):
            path.write_text(json.dumps({**profile, "teacher_number": "001", **bad}))
            with self.assertRaises(SystemExit):
                load_management(path, self.users)
        path.write_text(json.dumps(dict(profile, teacher_number="001", ipv4="10.44.77.2/24")))
        self.server.management = load_management(path, self.users)

        def login(number, mobile=True):
            body = {"number": number, "password": "mobile-pass", "remember_mobile": mobile}
            return self.request("POST", "/teacher/login", body)[1]["token"]

        for user in (self.alice, self.bob):
            self.users.set_password(user["id"], "mobile-pass")
        phone = login("001")
        body = {"code": "management"}
        for token in (login("002"), login("001", False), self.alice["token"], fixture.TOKEN):
            self.assertEqual(self.request("GET", "/courses", token=token), (200, {"courses": []}))
            self.assertEqual(self.request("POST", "/teach", body, token), (403, {}))
        self.assertEqual(self.request("POST", "/teach", body), (401, {}))
        self.assertNotEqual(self.request("POST", "/join", body)[0], 200)
        self.assertEqual(self.request("GET", "/courses", token=phone),
                         (200, {"courses": [], "management": True}))
        with patch.object(self.web, "call", side_effect=ApiError(503)):
            self.assertEqual(self.request("GET", "/courses", token=phone),
                             (200, {"courses": None, "management": True}))
            self.assertEqual(self.request("POST", "/teach", body, phone), (200, profile))
        self.server.management = None
        self.assertEqual(self.request("POST", "/teach", body, phone), (403, {}))
        self.server.management = load_management(path, self.users)
        self.users.forget_mobile(phone)
        self.assertEqual(self.request("POST", "/teach", body, phone), (401, {}))

    def test_mobile_login_persists_but_cannot_manage_courses(self):
        uid = self.alice["id"]
        self.users.set_password(uid, "phone-pass")
        own = self.create(self.alice["token"])
        other = self.create(self.bob["token"])
        credentials = {"number": "001", "password": "phone-pass", "remember_mobile": True}

        def login():
            status, data = self.request("POST", "/teacher/login", credentials)
            self.assertEqual(status, 200)
            return data["token"]

        phone, tablet = login(), login()
        self.assertNotEqual(phone, tablet)
        self.assertNotIn(phone, self.server.sessions.sessions)
        reopened = Users(self.db_path)
        self.addCleanup(reopened.close)
        self.assertEqual(reopened.mobile_owner(phone), uid)
        with patch("server.classroom.time.monotonic", return_value=10**10):
            self.assertEqual(self.request("GET", "/courses", token=phone), (200, {"courses": [own["code"]]}))
            self.assertEqual(self.request("POST", "/teach", own, phone)[0], 200)
        self.assertEqual(self.request("POST", "/teach", other, phone)[0], 403)
        for path in ("/courses", "/courses/protected", "/close"):
            self.assertEqual(self.request("POST", path, own, phone)[0], 401)
        self.assertEqual(self.request("POST", "/teacher/logout", {}, phone)[0], 200)
        self.assertIsNone(reopened.mobile_owner(phone))
        self.assertEqual(self.request("GET", "/courses", token=phone)[0], 401)
        self.assertEqual(self.request("GET", "/courses", token=tablet)[0], 200)
        self.users.set_enabled(uid, False)
        self.users.set_enabled(uid, True)
        self.assertEqual(self.request("GET", "/courses", token=tablet)[0], 401)
        phone = login()
        self.users.set_password(uid, "new-phone-pass")
        self.assertEqual(self.request("GET", "/courses", token=phone)[0], 401)

    def test_teacher_login_rate_limit_and_expiry(self):
        self.users.set_password(self.alice["id"], "teacher-pass")
        credentials = {"number": "001", "password": "teacher-pass"}
        with patch("server.classroom.time.monotonic", return_value=100):
            status, data = self.request("POST", "/teacher/login", credentials)
            self.assertEqual(status, 200)
        with patch("server.classroom.time.monotonic", return_value=100 + 8 * 3600):
            self.assertEqual(self.request("GET", "/courses", token=data["token"])[0], 401)
        wrong = {**credentials, "password": "bad-password"}
        for _ in range(5):
            self.assertEqual(self.request("POST", "/teacher/login", wrong)[0], 401)
        self.assertEqual(self.request("POST", "/teacher/login", credentials)[0], 429)

    def test_teachers_manage_only_their_own_courses(self):
        alice, bob = self.alice["token"], self.bob["token"]
        first = self.create(alice)
        second = self.create(bob, "course-pass")
        legacy = self.create(fixture.TOKEN)
        for token, own, other in ((alice, first, second), (bob, second, first)):
            self.assertEqual(self.request("GET", "/courses", token=token), (200, {"courses": [own["code"]]}))
            self.assertEqual(self.request("POST", "/teach", own, token)[1]["key"], "key-for-teachers-only")
            for course in (other, legacy):
                for path in ("/teach", "/close"):
                    self.assertEqual(self.request("POST", path, course, token), (403, {}))

        codes = [course["code"] for course in (first, second, legacy)]
        self.assertEqual(self.request("GET", "/courses", token=fixture.TOKEN), (200, {"courses": codes}))
        self.assertIsNone(self.users.owner(legacy["code"]))
        for course in (first, legacy):
            self.assertEqual(self.request("POST", "/teach", course, fixture.TOKEN)[0], 200)
            self.assertEqual(self.request("POST", "/close", course, fixture.TOKEN), (200, {}))
        self.assertEqual(self.request("POST", "/close", second, bob), (200, {}))
        for code in codes:
            self.assertIsNone(self.users.owner(code))

    def test_revocation_does_not_change_student_access(self):
        user_id, token = self.alice["id"], self.alice["token"]
        course = self.create(token, "course-pass")
        replacement = self.users.rotate(user_id)
        self.assertEqual(self.request("GET", "/courses", token=token), (401, {}))
        self.assertEqual(self.request("POST", "/teach", course, replacement)[0], 200)
        self.users.set_enabled(user_id, False)
        self.assertEqual(self.request("GET", "/courses", token=replacement), (401, {}))
        for path in ("/courses", "/courses/protected", "/teach", "/close"):
            self.assertEqual(self.request("POST", path, course, replacement), (401, {}))
        self.assertEqual(self.request("POST", "/teach", token=replacement), (401, {}))
        self.assertEqual(self.request("POST", "/teach", token=fixture.TOKEN), (400, {}))
        self.assertEqual(self.request("POST", "/status", course), (200, {"active": True}))
        self.assertEqual(self.request("POST", "/join", course), (403, {}))
        student = self.request("POST", "/join", {**course, "password": "course-pass"}, replacement)
        self.assertEqual(student[0], 200)
        self.assertNotEqual(student[1]["key"], "key-for-teachers-only")

    def test_failed_assignment_rolls_back_network_credentials_and_password(self):
        body = {"password": "course-pass"}
        with patch.object(self.users, "assign", side_effect=sqlite3.OperationalError):
            result = self.request("POST", "/courses/protected", body, self.alice["token"])
        self.assertEqual(result, (502, {}))
        self.assertFalse(self.web.networks)
        self.assertFalse(self.web.credentials)
        self.assertIsNone(self.passwords.db.execute("SELECT 1 FROM passwords").fetchone())


class ConfigurationTest(unittest.TestCase):
    def test_unconfigured_users_are_optional(self):
        with patch.dict(os.environ, {}, clear=True), configured_users() as users:
            self.assertIsNone(users)

    def test_configuration_requires_an_existing_absolute_path(self):
        with tempfile.TemporaryDirectory() as directory, patch.dict(os.environ):
            path = Path(directory) / "users.db"
            for invalid in ("", os.path.relpath(__file__), directory, str(path)):
                os.environ["CLASSROOM_USERS_DB"] = invalid
                with self.assertRaises(SystemExit):
                    configured_users()
            self.assertFalse(path.exists())
            Users(path).close()
            with configured_users() as users:
                self.assertEqual(users.list_users(), [])
