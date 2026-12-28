# The machine the README screenshots are taken on: a clean Ubuntu with demo projects only,
# so no real project names, paths or processes can appear in a published picture.
FROM ubuntu:24.04
ENV DEBIAN_FRONTEND=noninteractive
RUN apt-get update && apt-get install -y --no-install-recommends \
    libgtk-4-1 libadwaita-1-0 librsvg2-common adwaita-icon-theme-full fonts-inter \
    xvfb xauth dbus nodejs procps
# The same interface font GNOME-based desktops use, so text looks as it does on a real screen.
RUN mkdir -p /etc/gtk-4.0 && printf '[Settings]\ngtk-font-name=Inter 11\n' > /etc/gtk-4.0/settings.ini
COPY demo.sh /demo.sh
