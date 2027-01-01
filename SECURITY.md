# Security Policy

## Supported versions

| Version | Supported |
|---|---|
| default branch (`main`) | yes |
| latest 0.x minor | yes |
| anything else | no |

Security fixes ship in a patch release of the latest minor version.

## Reporting a vulnerability

Please report privately, not in a public issue: open a private security advisory at
<https://github.com/Avarok-Cybersecurity/afield/security/advisories/new>.

Include the version or commit, the command, and what the device is. Expect an acknowledgement within
a few days. Fixes are developed privately and disclosed with the patched release, crediting the
reporter unless you prefer otherwise.

## Threat model

afield runs your own project's programs on a device you chose, with the rights the device gives you
(the `shell` user on Android, your account on an SSH host).

**In scope:**

- A device or host that is connected making this computer write a file outside the places that were
  asked for (coverage and `--pull`), or run something.
- Another user of this computer or of the SSH host reaching a running session, or putting files
  where afield will run them. The session's socket is in a directory only you can open, and runners
  show a random token; the default directory on an SSH host must be yours.
- Text from a project or a device that ends up as a command in a shell.

**Out of scope:**

- What the tested programs do. They are your project's code.
- `pre_run_commands` and `post_run_commands` in the configuration file: they exist to run commands.
- RUSTSEC-2023-0071 (timing of RSA signatures) in `rsa`. Only the feature `direct`, which is off by default, contains it, through
  `rsadb`. ADB requires RSA. The key
  signs one token per connection on this computer, and a device sees the finished signature only. The
  advisory has no fixed release in the 0.9 line.
