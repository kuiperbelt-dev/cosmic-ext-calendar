#!/usr/bin/env bash
# Installs the two packages with apt in a fresh container, runs the programs, then removes them and checks
# that nothing is left. Usage: tools/check-deb.sh <folder with the .deb files> <image>
# (image: ubuntu:24.04, debian:13). DOCKER_CPUS limits the container's cores.
set -euo pipefail

dir=$(realpath "${1:?usage: check-deb.sh folder image}")
image=${2:?usage: check-deb.sh folder image}
cpus=()
[ -z "${DOCKER_CPUS:-}" ] || cpus=(--cpus "$DOCKER_CPUS")

docker run --rm "${cpus[@]}" -v "$dir":/dist:ro "$image" bash -euo pipefail -c '
export DEBIAN_FRONTEND=noninteractive
packages="cosmic-ext-calendar cosmic-ext-alerts"
apt-get update -qq
apt-get install -y --no-install-recommends /dist/cosmic-ext-calendar_*.deb /dist/cosmic-ext-alerts_*.deb

for p in $packages; do
    echo "installed: $p $(dpkg-query -W -f="\${Version}" "$p")"
done

echo "--- version and help"
cosmic-ext-calendar --version
cosmic-ext-calendar --help
cosmic-ext-alerts --version

# The programs are clients of Evolution Data Server over D-Bus, so the package they depend on
# must be there and must ship the D-Bus service files they ask for.
echo "--- Evolution Data Server"
dpkg -s evolution-data-server | grep -E "^Version:"
grep -l "org.gnome.evolution.dataserver" /usr/share/dbus-1/services/*.service | sed "s|^|service file: |"

echo "--- files"
dpkg -L $packages | grep . | sort > /tmp/files
dpkg-query -W -f="\${Conffiles}\n" $packages | awk "NF {print \$1}" > /tmp/conffiles
echo "conffiles: $(tr "\n" " " < /tmp/conffiles)"
id=dev.kuiperbelt.Calendar
old=io.github.prestonbrown.cosmic_ext_calendar
for f in /usr/bin/cosmic-ext-calendar /usr/bin/cosmic-ext-calendar-applet /usr/bin/cosmic-ext-alerts \
    /usr/share/applications/$id.desktop \
    /usr/share/applications/$id.Applet.desktop \
    /usr/share/applications/$old.desktop \
    /usr/share/applications/${old}_applet.desktop \
    /usr/share/icons/hicolor/scalable/apps/$id.svg \
    /usr/share/icons/hicolor/symbolic/apps/$id-symbolic.svg \
    /usr/share/metainfo/$id.metainfo.xml \
    /usr/lib/systemd/user/cosmic-ext-alerts.service \
    /usr/share/dbus-1/services/dev.kuiperbelt.Alerts.service \
    /usr/share/dbus-1/services/io.github.prestonbrown.cosmic_ext_alerts.service \
    /etc/xdg/autostart/dev.kuiperbelt.Alerts.desktop \
    /usr/share/doc/cosmic-ext-calendar/copyright \
    /usr/share/doc/cosmic-ext-alerts/copyright; do
    test -e "$f" || { echo "missing $f"; exit 1; }
done
# Container images drop man pages and most docs from what dpkg unpacks, so these are
# checked in the packages themselves.
# grep reads the whole list: with -q it stops at the match and dpkg-deb fails on the closed pipe.
in_package() { dpkg-deb -c /dist/$1_*.deb | grep " $2\$" > /dev/null || { echo "not in $1: $2"; exit 1; }; }
in_package cosmic-ext-calendar ./usr/share/man/man1/cosmic-ext-calendar.1.gz
in_package cosmic-ext-calendar ./usr/share/man/man1/cosmic-ext-calendar-applet.1.gz
in_package cosmic-ext-calendar ./usr/share/doc/cosmic-ext-calendar/THIRD-PARTY-LICENSES.md.gz
in_package cosmic-ext-alerts ./usr/share/man/man1/cosmic-ext-alerts.1.gz
in_package cosmic-ext-alerts ./usr/share/doc/cosmic-ext-alerts/THIRD-PARTY-LICENSES.md.gz

echo "--- dependencies"
dpkg -s $packages | grep -E "^(Package|Depends|Recommends|Suggests):"
for b in cosmic-ext-calendar cosmic-ext-calendar-applet cosmic-ext-alerts; do
    missing=$(ldd /usr/bin/$b | grep "not found" || true)
    test -z "$missing" || { echo "unresolved libraries of $b:"; echo "$missing"; exit 1; }
done

# Leftovers are files from the packages that are still on disk. After remove only
# configuration files (conffiles) may stay; after purge nothing may.
leftovers() {
    while read -r f; do
        if [ -f "$f" ] || [ -L "$f" ]; then echo "$f"; fi
    done < /tmp/files
}

echo "--- remove"
apt-get remove -y $packages
leftovers | sort > /tmp/left
hash -r
for b in cosmic-ext-calendar cosmic-ext-alerts; do
    if command -v $b > /dev/null; then echo "$b still on PATH"; exit 1; fi
done
unexpected=$(grep -vxFf /tmp/conffiles /tmp/left || true)
test -z "$unexpected" || { echo "left behind after remove: $unexpected"; exit 1; }
echo "kept after remove (conffiles): $(tr "\n" " " < /tmp/left)"

echo "--- purge"
for p in $packages; do
    # A package with no configuration files is gone from the dpkg database after remove.
    if dpkg -s $p > /dev/null 2>&1; then apt-get purge -y $p > /dev/null; fi
done
left=$(leftovers)
test -z "$left" || { echo "left behind after purge: $left"; exit 1; }
echo "OK $(cat /etc/os-release | sed -n "s/^PRETTY_NAME=//p")"
'
