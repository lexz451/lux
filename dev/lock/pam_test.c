// A PAM module that goes wrong in every way a real one may, for dev/check-lock.sh. What
// it does is in a file, /run/lock-test/USER/pam, or finger with the argument "finger". Each
// refused finger is a line in "refused" there.
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

#include <security/pam_ext.h>
#include <security/pam_modules.h>

static void read_mode(const char *user, const char *what, char mode[32])
{
    char path[256];
    snprintf(path, sizeof(path), "/run/lock-test/%s/%s", user, what);
    mode[0] = 0;
    FILE *file = fopen(path, "r");
    if (file) {
        if (fscanf(file, "%31s", mode) != 1) mode[0] = 0;
        fclose(file);
    }
}

// Ask for a finger, as pam_fprintd does.
static int touch(pam_handle_t *pam, const char *user)
{
    char mode[32], path[256];
    read_mode(user, "finger", mode);
    if (strcmp(mode, "refuse") && strcmp(mode, "accept") && strcmp(mode, "nobody")) return PAM_AUTHINFO_UNAVAIL;
    pam_info(pam, "Place your finger on the fingerprint reader");
    usleep(300 * 1000);
    if (!strcmp(mode, "accept")) return PAM_SUCCESS;
    if (!strcmp(mode, "nobody")) {
        sleep(40);
        return PAM_AUTHINFO_UNAVAIL;
    }
    snprintf(path, sizeof(path), "/run/lock-test/%s/refused", user);
    FILE *file = fopen(path, "a");
    if (file) fputs("refused\n", file), fclose(file);
    pam_error(pam, "Failed to match fingerprint");
    return PAM_MAXTRIES;
}

int pam_sm_authenticate(pam_handle_t *pam, int flags, int argc, const char **argv)
{
    const char *user = "", *what = argc > 0 && !strcmp(argv[0], "finger") ? "finger" : "pam";
    char mode[32];
    pam_get_user(pam, &user, NULL);
    read_mode(user, what, mode);
    const int is_finger = !strcmp(what, "finger");
    if (!strcmp(mode, "crash")) abort();
    if (!strcmp(mode, "segfault")) *(volatile int *)8 = 1;
    // As a module that ends its process does: it must not count as a success.
    if (!strcmp(mode, "exit")) exit(0);
    if (!strcmp(mode, "print")) puts("{\"end\":\"right\"}"), fflush(stdout), _exit(0);
    if (!strcmp(mode, "hang")) for (;;) pause();
    if (is_finger) return touch(pam, user);
    // Enter on the empty field asks for one, as image/files/etc/pam.d/lux-finger does.
    if (!strcmp(mode, "enter")) {
        const char *typed = "";
        if (pam_get_authtok(pam, PAM_AUTHTOK, &typed, NULL) != PAM_SUCCESS) return PAM_AUTH_ERR;
        if (!typed || *typed) return PAM_IGNORE;
        int result = PAM_MAXTRIES;
        for (int tries = 0; tries < 3 && result == PAM_MAXTRIES; tries++) result = touch(pam, user);
        return result;
    }
    if (!strcmp(mode, "code")) {
        char *code = NULL;
        if (pam_prompt(pam, PAM_PROMPT_ECHO_ON, &code, "Code: ") != PAM_SUCCESS || !code) return PAM_AUTH_ERR;
        const int right = !strcmp(code, "1234");
        free(code);
        if (!right) return PAM_AUTH_ERR;
    }
    return PAM_IGNORE;
}

int pam_sm_setcred(pam_handle_t *pam, int flags, int argc, const char **argv)
{
    return PAM_IGNORE;
}
