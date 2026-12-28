#!/usr/bin/env python3
"""Simule un pavé tactile via uinput et joue tous les gestes (root, dans une VM)."""
import fcntl
import math
import os
import struct
import sys
import time

SYN, KEY, ABS = 0, 1, 3
SLOT, MTX, MTY, TID = 0x2F, 0x35, 0x36, 0x39
TOUCH, OUTILS = 0x14A, {1: 0x145, 2: 0x14D, 3: 0x14E, 4: 0x14F}


def iow(n, taille):
    return (1 << 30) | (taille << 16) | (ord("U") << 8) | n


fd = os.open("/dev/uinput", os.O_WRONLY)
for e in (KEY, ABS):
    fcntl.ioctl(fd, iow(100, 4), e)
for k in (TOUCH, 0x110, *OUTILS.values()):
    fcntl.ioctl(fd, iow(101, 4), k)
for p in (0, 2):  # pointeur, pavé cliquable
    fcntl.ioctl(fd, iow(110, 4), p)
for code, maxi, res in ((0, 4000, 40), (1, 2800, 40), (SLOT, 4, 0),
                        (MTX, 4000, 40), (MTY, 2800, 40), (TID, 65535, 0)):
    fcntl.ioctl(fd, iow(103, 4), code)
    fcntl.ioctl(fd, iow(4, 28), struct.pack("Hxx6i", code, 0, 0, maxi, 0, 0, res))
fcntl.ioctl(fd, iow(3, 92), struct.pack("4H80sI", 3, 0x5EDA, 1, 1, b"Pave virtuel Seda", 0))
fcntl.ioctl(fd, (ord("U") << 8) | 1)
ident = 0


def ev(t, c, v):
    os.write(fd, struct.pack("qqHHi", 0, 0, t, c, v))


def jouer(n, position, duree=0.6, pas=30):
    """position(i, t) donne le point du doigt i à l'instant t (0 à 1)."""
    global ident
    for i in range(n):
        ident += 1
        ev(ABS, SLOT, i)
        ev(ABS, TID, ident)
        x, y = position(i, 0)
        ev(ABS, MTX, int(x))
        ev(ABS, MTY, int(y))
    ev(KEY, TOUCH, 1)
    ev(KEY, OUTILS[n], 1)
    ev(SYN, 0, 0)
    for k in range(1, pas + 1):
        time.sleep(duree / pas)
        for i in range(n):
            x, y = position(i, k / pas)
            ev(ABS, SLOT, i)
            ev(ABS, MTX, int(x))
            ev(ABS, MTY, int(y))
        ev(SYN, 0, 0)
    for i in range(n):
        ev(ABS, SLOT, i)
        ev(ABS, TID, -1)
    ev(KEY, TOUCH, 0)
    ev(KEY, OUTILS[n], 0)
    ev(SYN, 0, 0)
    time.sleep(1.5)


def glisse(n, dx, dy):
    return lambda i, t: (1200 + i * 450 + dx * t, 1400 + (i % 2) * 90 + dy * t)


def cercle(n, r0, r1):
    def f(i, t):
        a, r = 2 * math.pi * i / n + 0.6, r0 + (r1 - r0) * t
        return 2000 + r * math.cos(a), 1400 + r * math.sin(a)
    return f


time.sleep(float(sys.argv[1]) if len(sys.argv) > 1 else 12)
for nom, n, f, d in (
    ("3-haut", 3, glisse(3, 0, -1000), 0.6), ("3-bas", 3, glisse(3, 0, 1000), 0.6),
    ("3-gauche", 3, glisse(3, -1000, 0), 0.6), ("3-droite", 3, glisse(3, 1000, 0), 0.6),
    ("4-haut", 4, glisse(4, 0, -1000), 0.6), ("4-bas", 4, glisse(4, 0, 1000), 0.6),
    ("(4 doigts à droite : rien)", 4, glisse(4, 900, 0), 0.6),
    ("pincer", 4, cercle(4, 1100, 350), 1), ("ecarter", 4, cercle(4, 350, 1100), 1),
    ("3-maintien", 3, glisse(3, 0, 0), 1.2), ("4-maintien", 4, glisse(4, 0, 0), 1.2)):
    print("joué :", nom, flush=True)
    jouer(n, f, d)
