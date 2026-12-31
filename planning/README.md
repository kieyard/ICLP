# ICLP Rust Rewrite: Planning

This folder holds the high-level design documents for the Rust rewrite of
ICLP (Integrated Circuit Layout Program).

The original Python/Tkinter version is kept on the `archive/python-original`
branch for historical reference.

## Documents

| # | Document | What it covers |
|---|----------|----------------|
| 00 | [Vision](00-vision.md) | Who ICLP is for, what it must do, and what it deliberately won't do |
| 01 | [Architecture](01-architecture.md) | Crate layout, data model, editing model, rendering |
| 02 | [Technology & DRC](02-technology-and-drc.md) | Technology files, the design rule engine, user-written rules, rule explanations |
| 03 | [Academy](03-academy.md) | The built-in learning system: lesson format, guided steps, "planned mistakes", progress |
| 04 | [Verification & Simulation](04-verification-and-simulation.md) | Extraction, LVS, logic and SPICE simulation |
| 05 | [File Formats & Interop](05-file-formats.md) | Native format, GDSII/OASIS/CIF, working with KLayout, Magic and OpenLane |
| 06 | [User Experience](06-user-experience.md) | Beginner-first UI principles, modes, accessibility |
| 07 | [Roadmap](07-roadmap.md) | Milestones from first window to taping out a RISC-V core |
| 08 | [Decisions](08-decisions.md) | Architecture decision records (ADRs): choices made and why |

The curriculum itself lives in [`../lessons`](../lessons/README.md).

## Guiding principle

> **A professional-grade layout tool that teaches you as you use it.**
>
> Every feature is designed twice: once for the expert who wants speed, and once
> for the beginner who needs to know *what* it does and *why it matters*.

## Status

ICLP is being built along the [roadmap](07-roadmap.md), which shows what is done. None of this is set in stone: these documents are meant to be
argued with, changed and grown. Record significant changes of direction as a
new entry in [08-decisions.md](08-decisions.md).
