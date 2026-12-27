# Security

Please report a security problem privately, with **Report a vulnerability** on the repository's Security tab, and not in
an issue.

What's most worth reporting:

- An AI client connected with `guipui-mcp` reading something marked `.private()`, or doing something risky without a yes.
  [docs/mcp.md](docs/mcp.md) has the threat model, and what it leaves out.
- A picture, SVG, font or model that crashes an application or makes it use a great deal of memory or time.
- Text in a password field reaching anything but the application.

Only the latest version gets fixes.
