# Security policy

DeepScannerr reads code that its users cannot share, often from repositories they do not trust. A flaw that lets a scanned repository make it open a connection, run code, read or write outside the scanned directory, or leak a secret it masks, is a vulnerability. So is anything that breaks the promises in the [security review](docs/security.md).

## Report a vulnerability

Report it privately, never in a public issue, pull request or discussion:

1. Open the repository's [Security tab](https://github.com/GpEarr/DeepScannerr/security) and choose **Report a vulnerability**.
2. Describe what an attacker controls (usually the content of the scanned directory), what they obtain, and how to reproduce it: the smallest directory or file that shows it, the command, and the version (`deepscannerr --version` or the commit).

Only the maintainers see the report. You can follow it and talk with them there.

## What happens next

- We confirm that we received it within 7 days.
- We tell you whether we accept it, and our plan, within 30 days.
- We fix it on `develop`, release the fix, and then publish a security advisory that credits you, unless you prefer not to be named.

Please give us the time to release a fix before you disclose the issue; 90 days is the usual limit, and we will agree on a date with you.

## Supported versions

DeepScannerr has no release yet. Until the first one, fixes go to the latest commit of `develop` and `main`. From the first release on, the latest minor version receives security fixes.

## Out of scope

- Findings that need the attacker to run commands on the machine already, or to change DeepScannerr's own configuration.
- The precise level (`--precise`) runs the toolchains of the scanned languages, as documented; a flaw in a toolchain itself belongs to its project. A way to make DeepScannerr run them with the network, or with code of the scanned repository, is in scope.
