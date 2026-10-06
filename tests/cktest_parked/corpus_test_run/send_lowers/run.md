# Run — send_lowers

Revived from `corpus_parked/send_pending` (2026-08-11), and RENAMED — it was a *negative* gate pinning "send does not lower yet", and that error no longer exists. Its own header named this graduation.

Now a real `Actor::start` + `send`: the sink receives one message and prints.

```run
exit: 0
stdout: "ping received\n"
```
