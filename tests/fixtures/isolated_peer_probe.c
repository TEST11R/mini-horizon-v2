/* Only the lab health fixture runs inside this sandbox. */
#define main check_isolation
#include "isolation_probe.c"
#undef main

#include <sys/socket.h>
#include <sys/un.h>

static int transfer(int fd, unsigned char *buf, size_t size, int send_reply) {
    while (size != 0) {
        ssize_t n = send_reply ? write(fd, buf, size) : read(fd, buf, size);
        if (n < 0 && errno == EINTR) continue;
        if (n <= 0) return 0;
        buf += n;
        size -= (size_t)n;
    }
    return 1;
}

int main(int argc, char **argv) {
    if (check_isolation(argc, argv) != 0 || getpid() != 1) return 10;
    if (fcntl(3, F_GETFD) != -1 || errno != EBADF) return 11;
    if (fcntl(STDIN_FILENO, F_GETFD) != -1 || errno != EBADF) return 16;
    int fd = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
    struct sockaddr_un address = {.sun_family = AF_UNIX, .sun_path = "/health"};
    if (fd < 0 || connect(fd, (struct sockaddr *)&address, sizeof(address)) != 0) return 12;
    unsigned char frame[21];
    if (!transfer(fd, frame, 20, 0) ||
        memcmp(frame, "MH2P\x01\x01\0\0", 8) != 0 ||
        memcmp(frame + 16, "\0\0\0\0", 4) != 0) return 13;
    frame[5] = 2;
    frame[19] = 1;
    frame[20] = 1;
    if (!transfer(fd, frame, sizeof(frame), 1)) return 14;
    ssize_t remaining;
    do {
        remaining = read(fd, frame, sizeof(frame));
    } while (remaining < 0 && errno == EINTR);
    close(fd);
    return remaining == 0 ? 0 : 15;
}
