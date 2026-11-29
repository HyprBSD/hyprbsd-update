# Security

hyprbsd-update runs as the person using it and starts HyprBSD's update as root through pkexec.
Please report anything that makes it answer the update's question yes without the person
choosing Update now, run anything else through pkexec, or tell someone an update was installed,
or that nothing was, when that isn't so.

## Reporting a problem

Don't open a public issue. Report it privately, either:

- through GitHub: the repository's **Security** tab, **Report a vulnerability**; or
- by email to security@hyprbsd.org.

Please include the FreeBSD version (`freebsd-version -ku`), the versions of hyprbsd-update and
hyprbsd (`pkg info hyprbsd-update hyprbsd`), and the steps that show the problem.

## Supported versions

Fixes go into the latest release.
