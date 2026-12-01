#!/bin/bash
set -e

# Octessera boots its own kernel; keep pi-gen's export-image dist-upgrade from swapping the boot chain.
# Held first: a package script reading this script's stdin during apt-get would swallow later lines.
dpkg-query -W -f '${db:Status-Abbrev} ${Package}\n' |
    awk '$1 == "ii" && $2 ~ /^(linux-(image|headers)-|raspi-firmware$|rpi-eeprom$)/ { print $2 }' |
    xargs -r apt-mark hold >/dev/null
apt-mark showhold | grep -qx 'linux-image-rpi-v8'

apt-get update
apt-get install -y --no-install-recommends \
    libasound2 \
    alsa-utils \
    bluez-alsa-utils \
    libusb-1.0-0 \
    ca-certificates \
    coreutils \
    device-tree-compiler \
    dosfstools \
    exfatprogs \
    initramfs-tools \
    i2c-tools \
    jq \
    python3-minimal \
    openssh-server \
    spi-tools \
    network-manager \
    dnsmasq \
    hostapd \
    wireless-tools \
    iw \
    iproute2 \
    unzip \
    util-linux

grep -qxF "i2c-dev" /etc/modules || echo "i2c-dev" >> /etc/modules
grep -qxF "spi-bcm2835" /etc/initramfs-tools/modules || echo "spi-bcm2835" >> /etc/initramfs-tools/modules
grep -qxF "spidev" /etc/initramfs-tools/modules || echo "spidev" >> /etc/initramfs-tools/modules
