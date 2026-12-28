// A PAM module that goes wrong in every way a real one may, for dev/check-lock.sh. What
// it does is in a file, /run/lock-test/USER/pam, or finger with the argument "finger".
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

#include <security/pam_ext.h>
#include <security/pam_modules.h>

int pam_sm_authenticate(pam_handle_t *pam, int flags, int argc, const char **argv)
{
    const char *user = "", *what = argc > 0 && !strcmp(argv[0], "finger") ? "finger" : "pam";
    char path[256], mode[32] = "";
    pam_get_user(pam, &user, NULL);
    snprintf(path, sizeof(path), "/run/lock-test/%s/%s", user, what);
    FILE *file = fopen(path, "r");
    if (file) {
        if (fscanf(file, "%31s", mode) != 1) mode[0] = 0;
        fclose(file);
    }
    const int is_finger = !strcmp(what, "finger");
    if (!strcmp(mode, "crash")) abort();
    if (!strcmp(mode, "segfault")) *(volatile int *)8 = 1;
    // As a module that ends its process does: it must not count as a success.
    if (!strcmp(mode, "exit")) exit(0);
    if (!strcmp(mode, "print")) puts("{\"end\":\"right\"}"), fflush(stdout), _exit(0);
    if (!strcmp(mode, "hang")) for (;;) pause();
    if (is_finger) {
        if (!strcmp(mode, "refuse") || !strcmp(mode, "accept") || !strcmp(mode, "nobody")) {
            pam_info(pam, "Place your finger on the fingerprint reader");
            usleep(300 * 1000);
        }
        if (!strcmp(mode, "refuse")) return PAM_AUTH_ERR;
        if (!strcmp(mode, "accept")) return PAM_SUCCESS;
        if (!strcmp(mode, "nobody")) sleep(40);
        return PAM_AUTHINFO_UNAVAIL;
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
