---
title: Resource use
weight: 25
description: See how much memory, CPU and disk each machine and sandbox uses, now and over time.
---

# Resource use

At the end of this guide you can tell which sandbox is using a machine's memory and CPU, how that changed over the last day or month, and whether the disk is running low.

## In the app

- The sidebar shows two short bars per machine: memory on top, CPU below (blue, amber past 75%, red past 90%). Hover for the numbers.
- A machine's page shows memory, CPU and disk cards, and every sandbox's memory and CPU against its own size, the busiest first.

Both update every 3 seconds.

## In the terminal

1. List sandboxes with what each uses now:

   ```sh
   dine ls
   ```

   MEM is memory in use of the sandbox's size (`3.1G/8G`), CPU is cores in use (`1.25`), DISK what its disk holds.
2. Add the peak memory and average CPU over a range (`1h`, `24h`, `7d`, `30d` or `all`):

   ```sh
   dine ls --range 24h
   ```

3. Check the machine itself (`dined` answers, memory, disk); it exits 1 and names what needs you:

   ```sh
   dine doctor
   ```

**What you should see:** a table of sandboxes with MEM, CPU and DISK, and under it a note if the disk is low.

## Vitals

`dined` records every sandbox's CPU and memory every 3 seconds for its whole life: every reading for the last 24 hours, then one point per minute (average and peak) for 90 days, and its starts, stops, resizes and out-of-memory kills. It survives restarts and is deleted with the sandbox. A sandbox that has run for 90 days keeps about 2.4 MB of history.

```sh
dine vitals <workspace>
dine vitals <workspace> --range 7d
```

Without a range it prints the last 15 minutes, every reading. Memory in use is what the sandbox's own kernel goes by, so a sandbox near its size is one about to have a process killed: [resize it](resize.md).

## Low disk

`dined` checks the disk every minute. Below 10% free (but never asking for more than 20 GB), it tells the owner once ("Machine low on disk", in the bell and by email or push where set), and `dine ls` and `dine doctor` name the five biggest folders. Below 5% free (at most 10 GB), new sandboxes are refused; running ones are never touched.

## Related

- [Resize a sandbox](resize.md)
- [Pause a sandbox](pause.md)
- [Notifications](notifications.md)
