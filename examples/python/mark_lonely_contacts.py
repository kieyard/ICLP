# SPDX-License-Identifier: GPL-2.0-or-later
"""Marks the contacts that have no other contact close by. If such a contact fails, so
does the chip.

Run it in ICLP with Script > Run Script. `cell` is the open cell, and `show` marks places
in it.
"""

CLOSE = 4  # lambda

lonely = []
contacts = cell.region("contact").pieces()
for contact in contacts:
    x0, y0, x1, y1 = contact.box
    around = design.region([(x0 - CLOSE, y0 - CLOSE, x1 + CLOSE, y1 + CLOSE)])
    if len((cell.region("contact") & around).pieces()) == 1:
        lonely.append(contact)

show(lonely)
print(len(lonely), "of", len(contacts), "contacts are on their own")
