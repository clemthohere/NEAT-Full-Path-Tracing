#!/bin/sh
# Where everything lies in the light's buffer, for lab.cpp: the plain numbers of shared.hlsli (of the usual size).
awk '/^#ifdef BIG/ { skip = 1; next } /^#else/ && skip { skip = 0; next } /^#ifdef|^#ifndef/ { deep++ } /^#endif/ { next } !skip && /^#define [A-Z_0-9]+ / { sub(/[ \t]*\/\/.*/, ""); print }' "$1"
