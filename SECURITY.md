# Security

## Reporting a problem

Report it privately: open the [Security tab](https://github.com/AallynReed/FoxDen/security) and
press "Report a vulnerability". Please do not open a public issue or post it on Discord.

Say what you found, which FoxDen version it is in and how to reproduce it. You should get a first
answer within a week. Once a fix is released you are credited in the advisory, unless you would
rather not be.

## What counts

FoxDen runs a Windows service as SYSTEM, talks to hardware through the PawnIO driver, installs and
updates itself, and can be controlled by AI assistants. Reports about any of these are welcome,
for example:

- a normal user or another program gaining administrator or SYSTEM rights through the service, the
  installer or the updater
- an update or installer that can be replaced or tampered with
- a way to write to a device, fan or pump that skips FoxDen's checks, or that can damage hardware
- an AI assistant doing something that should have waited for Apply, or recording the microphone
  without being asked
- anything that sends data FoxDen says it does not send (see Privacy in the README)

A device that does not light up or shows the wrong colours is a bug, not a security problem: use a
[device report](https://github.com/AallynReed/FoxDen/issues/new/choose).

## Supported versions

Only the latest release gets fixes. The app updates itself, so the fix reaches installed copies
with the next release.
