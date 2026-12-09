# A reader's machine for the ckc the book's site offers: Debian with GNU binutils for the `as` and `ld` ckc runs, and
# nothing of this repo. scripts/book-archive.sh tags the image with this file's hash and builds it only when no image
# of that tag exists.
FROM debian:stable-slim
RUN apt-get update && apt-get install -y --no-install-recommends binutils && rm -rf /var/lib/apt/lists/*
