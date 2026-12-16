/* Lab-only, statically linked. No hosts, sockets, services or inputs are run. */
#include <errno.h>
#include <fcntl.h>
#include <ifaddrs.h>
#include <stdio.h>
#include <string.h>
#include <sys/resource.h>
#include <unistd.h>

static int absent(const char *path) {
    int fd = open(path, O_RDONLY);
    if (fd >= 0) {
        close(fd);
        return 0;
    }
    return errno == ENOENT;
}

int main(int argc, char **argv) {
    if (argc != 2 || !absent(argv[1]) || !absent("/usr/bin/sh")) return 2;
    struct ifaddrs *list;
    if (getifaddrs(&list) != 0) return 3;
    for (const struct ifaddrs *p = list; p != NULL; p = p->ifa_next) {
        if (strcmp(p->ifa_name, "lo") != 0) {
            freeifaddrs(list);
            return 4;
        }
    }
    freeifaddrs(list);
    struct rlimit limits;
    if (getrlimit(RLIMIT_CPU, &limits) || limits.rlim_max != 2) return 5;
    if (getrlimit(RLIMIT_AS, &limits) || limits.rlim_max != 134217728) return 6;
    if (getrlimit(RLIMIT_NOFILE, &limits) || limits.rlim_max != 32) return 7;
    if (getrlimit(RLIMIT_CORE, &limits) || limits.rlim_max != 0) return 8;
    puts("probe passed: disposable marker and shell absent; no non-loopback interface; hard limits set");
    return 0;
}
