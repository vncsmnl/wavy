# Security

Report a vulnerability through **Security → Report a vulnerability** on GitHub, not in a public issue. Do not attach your database or exports: they contain personal data.

Known limit: the local database and exported files are not encrypted. See [docs/DATABASE.md](docs/DATABASE.md#encryption).

Wavy's only network request is the check for a new version. See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md#security-and-privacy).
