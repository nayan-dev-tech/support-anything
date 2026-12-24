# Security Policy

## Reporting a Vulnerability

Please report security issues privately using **GitHub Security Advisories** rather than opening a public issue.

## Security Design Guarantees

- **Zero `System32` / `SysWOW64` writes:** compatibility DLLs are deployed strictly per-app with tracked `.sa-bak` backups and 1-click Restore.
- **Anti-Cheat protection:** known anti-cheat titles are blocked from DLL injection automatically.
- **TLS & archive safety:** downloads use `rustls` over HTTPS with SHA-256 logging, and `.tar` extraction rejects path-traversal entries (`..` / absolute paths).
- **No arbitrary remote execution:** Support Anything never executes downloaded scripts or unverified DLL mirrors.
