<!-- Vendored 2026-12-17 from https://kiro.dev/docs/ide/remote-development as the page's published Markdown twin (.md). sha256 of that Markdown: c44c3e075428c2ab270aeb22605cad5ccb7df18a297ac8906ff69ac27366301a -->

> ## Documentation Index
> Fetch the complete documentation index at: https://kiro.dev/llms.txt
> Use this file to discover all available pages before exploring further.

# Remote development

> Choose Remote SSH or Dev Containers to work in a supported remote environment from Kiro IDE.

Remote development lets Kiro IDE open your workspace where its code and tools run. Connect to a Linux host with Remote SSH, reopen a project in its Dev Container, or open a Kiro-managed Cloud Session in the IDE. The editor stays on your computer while files, terminals, and Kiro agent work run in the selected environment.

Remote development uses compute that you manage, rather than Kiro-managed cloud sessions. Use only hosts and Dev Container configurations that you trust. For Kiro-managed compute that keeps running without an IDE connection, use [cloud sessions](https://kiro.dev/docs/cloud-sessions.md).

## Choose a remote environment

| Your goal | Use | Where work runs |
| --- | --- | --- |
| Work with a project on a Linux host | [Remote SSH](https://kiro.dev/docs/ide/remote-development/ssh.md) | On the SSH host |
| Use the environment defined by your project | [Dev Containers](https://kiro.dev/docs/ide/remote-development/dev-containers.md) | In a container on your computer or an SSH host |
| Use a project container on a Linux host | Remote SSH, then Dev Containers | In a container on the SSH host |
| Open Kiro-managed compute in the IDE | [IDE Cloud Sessions](https://kiro.dev/docs/ide/remote-development/cloud-sessions.md) | In a managed cloud sandbox |

## Work safely

Remote code and project setup commands can run in the remote environment. Some remote features can also communicate with your computer.

Extensions installed on a remote host run when you connect, and they can run code on your computer. Before Kiro connects to a remote host you have not trusted, it asks whether you trust it. Select **Don't Connect** to cancel: in Kiro IDE 1.5.37 or later, Kiro then opens no connection to the host. Kiro remembers your answer for that host until you close the window. Select **Always trust this remote host** to remember it on this computer.

Verify a new or changed SSH host key before connecting. Review a Dev Container configuration before Kiro runs it. Keep private keys, passwords, certificates, and access tokens out of prompts and project files.

## Related documentation

- [Connect with Remote SSH](https://kiro.dev/docs/ide/remote-development/ssh.md)
- [Develop in Dev Containers](https://kiro.dev/docs/ide/remote-development/dev-containers.md)
- [Open Cloud Sessions in the IDE](https://kiro.dev/docs/ide/remote-development/cloud-sessions.md)
- [Cloud sessions](https://kiro.dev/docs/cloud-sessions.md)
- [Authentication](https://kiro.dev/docs/getting-started/authentication.md)
- [Privacy and security](https://kiro.dev/docs/privacy-and-security.md)
- [TLS inspection compatibility](https://kiro.dev/docs/enterprise/tls-inspection.md)
