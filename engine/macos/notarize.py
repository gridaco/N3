"""Submit the tested Developer ID archive, staple the ticket and recheck the final ZIP."""

import json
from pathlib import Path
import subprocess
import sys
import tempfile

from . import bundle, verify


def require_developer_id(app):
    subprocess.run(["codesign", "--verify", "--strict", "--deep", app], check=True)
    details = subprocess.run(["codesign", "-d", "--verbose=4", app], check=True, text=True, capture_output=True)
    if "Authority=Developer ID Application:" not in details.stderr or "(runtime)" not in details.stderr:
        raise ValueError("build with N3_SIGN_IDENTITY set to a Developer ID Application identity first")


def submit(archive, profile):
    output = subprocess.check_output([
        "xcrun", "notarytool", "submit", archive, "--keychain-profile", profile, "--wait", "--output-format", "json",
    ])
    receipt = json.loads(output)
    if receipt["status"] != "Accepted":
        raise ValueError(f"Apple did not accept submission {receipt['id']}")
    print(f"Accepted submission {receipt['id']}")


def check_ticket(app):
    subprocess.run(["xcrun", "stapler", "validate", app], check=True)
    subprocess.run(["spctl", "--assess", "--type", "execute", app], check=True)


def replace_archive(app, archive, cargo):
    finished = app.parent / archive.name
    bundle.pack(app, finished)
    verify.verify(finished, cargo, True)
    # A valid code signature alone does not tell us that the ticket survived the ZIP.
    with tempfile.TemporaryDirectory(dir="/private/tmp", prefix="n3 download ") as download:
        subprocess.run(["ditto", "-x", "-k", finished, download], check=True)
        moved = Path(download) / bundle.APP
        require_developer_id(moved)
        check_ticket(moved)
    finished.replace(archive)


def main(profile):
    cargo = bundle.metadata()
    archive = bundle.archive(bundle.version(cargo))
    with tempfile.TemporaryDirectory(dir=bundle.BUILD) as scratch:
        app = Path(scratch) / bundle.APP
        subprocess.run(["ditto", "-x", "-k", archive, scratch], check=True)
        require_developer_id(app)
        verify.verify(archive, cargo, True)
        submit(archive, profile)
        subprocess.run(["xcrun", "stapler", "staple", app], check=True)
        check_ticket(app)
        replace_archive(app, archive, cargo)
    print(archive)


if __name__ == "__main__":
    main(sys.argv[1])
