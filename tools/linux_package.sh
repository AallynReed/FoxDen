#!/usr/bin/env bash
# Installs FoxDen's package in a fresh container of a distro, then starts it there.
# Usage: linux_package.sh <folder with the packages> <folder for pictures>
set -euo pipefail

packages=$(realpath "$1")
pictures=$2
. /etc/os-release
echo "== $PRETTY_NAME"

if command -v apt-get > /dev/null; then
    export DEBIAN_FRONTEND=noninteractive
    apt-get update -qq
    apt-get install -y -qq --no-install-recommends "$packages"/*.deb > /dev/null
    apt-get install -y -qq --no-install-recommends xvfb xauth openbox xdotool wmctrl imagemagick dbus > /dev/null
elif command -v dnf > /dev/null; then
    dnf install -y -q "$packages"/*.rpm > /dev/null
    dnf install -y -q xorg-x11-server-Xvfb xorg-x11-xauth openbox xdotool wmctrl ImageMagick dbus-daemon \
        dejavu-sans-fonts dejavu-sans-mono-fonts procps-ng > /dev/null
elif command -v pacman > /dev/null; then
    pacman -Syu --noconfirm > /dev/null
    pacman -U --noconfirm "$packages"/*.pkg.tar.zst > /dev/null
    pacman -S --noconfirm --needed xorg-server-xvfb xorg-xauth openbox xdotool wmctrl imagemagick dbus \
        ttf-dejavu > /dev/null
else
    echo "no package manager this test knows"
    exit 1
fi

cd "$(dirname "$0")/.."
dbus-run-session -- xvfb-run -a -s '-screen 0 1280x800x24' bash tools/linux_start.sh foxden "$pictures"
