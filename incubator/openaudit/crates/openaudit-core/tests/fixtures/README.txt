SYNTHETIC FIXTURES. Everything in this folder was written by hand for the OpenAudit tests.
No file comes from a real computer, a real advisory database or a real project.
Package names starting with "fixture-" and advisory ids starting with "TEST-" do not exist.
hosts/<name>/ is a synthetic host snapshot read by FixtureProbe:
  host.json      os, hostname, admin, clock (evaluation time for age checks)
  files/         files at their absolute paths (files/etc/passwd = /etc/passwd)
  meta.txt       "<octal mode> <uid> <gid> <f|d|l> <mtime or -> <path>" for stat/walk, "denied <path>" for unreadable paths
  commands/      <id>.out stdout, <id>.err stderr, <id>.exit exit code; no file = program missing
