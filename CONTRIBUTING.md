# Contributing to RaveCMS

Thank you for your interest in contributing!

## Security First

When contributing code, please keep security in mind:
- **Parameterized Queries**: ALWAYS use `sqlx` bind parameters (`?`). NEVER use `format!` to build SQL strings with user input.
- **Input Sanitization**: Always validate and sanitize user input before using it in logic or storage.
- **No Secrets**: Never commit real API keys, passwords, or secrets to the repository. Use `.env.example` as a template.
- **WASM Sandbox**: Respect the plugin sandbox boundaries. Do not attempt to bypass memory or system call limits.

## Pull Request Process

1. Fork the repository and create your branch from `main`.
2. Ensure your code follows the existing style and passes all lints (`cargo clippy`).
3. Include tests for any new features or bug fixes.
4. Update the documentation if necessary.
5. If your PR addresses a security issue, please follow our [Security Policy](SECURITY.md) instead of opening a public PR.
