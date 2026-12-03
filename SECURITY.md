# Security policy

Smart Scheduler runs commands, scripts and system actions on the user's computer, so
security reports are taken seriously.

## Reporting a vulnerability

Please **don't open a public issue**. Report it privately on GitHub: go to the
repository's **Security** tab and choose **Report a vulnerability**. Include what an
attacker could do, the steps to reproduce, and the version you tested.

You'll get a reply within a week. Fixes ship as a new release, which installed copies
pick up through the in-app updater.

## Supported versions

Only the latest release gets security fixes.

## What's in scope

For example:

- running a task or step that the user didn't approve, or bypassing the approval fingerprint;
- getting around a permission turned off in Settings → Safety, or the protected paths;
- injecting commands through step results, file names or other dynamic values;
- installing an update that isn't signed with the project's key;
- secrets leaking into logs, history, exports or backups.

A task the user approved doing what its steps say is not a vulnerability.
