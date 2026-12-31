/* A libxcb.a that opens the libxcb of the computer the first time the app connects to X11, so that
 * the program starts without it and needs no copy of it.
 *
 * A copy inside the program would be wrong, not only bigger. The app hands its X11 connection to
 * the graphics driver, which is a shared library linked to the computer's libxcb. That connection is
 * a private structure of libxcb, and it numbers the X11 extensions with a counter each copy has for
 * itself (`next_global_id` in xcb_ext.c): with two copies, the driver would take the keyboard's
 * extension for its own. The driver brings libxcb with it, so there is always one to open.
 *
 * Every other function takes a connection, or what came through one, so nothing is called before
 * xcb_connect. One that is missing here stops the build at the link. */
#include <dlfcn.h>
#include <pthread.h>
#include <stdio.h>

#define EACH(forward) \
    forward(xcb_connection_has_error) \
    forward(xcb_discard_reply) \
    forward(xcb_discard_reply64) \
    forward(xcb_disconnect) \
    forward(xcb_flush) \
    forward(xcb_generate_id) \
    forward(xcb_get_atom_name) \
    forward(xcb_get_atom_name_name) \
    forward(xcb_get_atom_name_name_length) \
    forward(xcb_get_atom_name_reply) \
    forward(xcb_get_extension_data) \
    forward(xcb_get_file_descriptor) \
    forward(xcb_get_maximum_request_length) \
    forward(xcb_get_setup) \
    forward(xcb_poll_for_event) \
    forward(xcb_poll_for_reply64) \
    forward(xcb_popcount) \
    forward(xcb_prefetch_maximum_request_length) \
    forward(xcb_request_check) \
    forward(xcb_send_request) \
    forward(xcb_send_request64) \
    forward(xcb_send_request_with_fds64) \
    forward(xcb_wait_for_event) \
    forward(xcb_wait_for_reply) \
    forward(xcb_wait_for_reply64)

/* Each function only jumps to the real one, so its arguments and its result are left alone. */
#define JUMP(name) \
    static __attribute__((used)) void *volatile name##_there __asm__(#name "_there"); \
    __asm__(".pushsection .text\n" \
            ".globl " #name "\n" \
            ".hidden " #name "\n" \
            ".type " #name ", @function\n" \
            #name ": jmp *" #name "_there(%rip)\n" \
            ".size " #name ", . - " #name "\n" \
            ".popsection\n");
EACH(JUMP)

typedef void *(*connect_function)(const char *, int *);
static connect_function connect_there;

/* What xcb_connect gives when there is no libxcb: a connection in error, as when there is no X11
 * server. Those who connect ask for the error, then close it. */
static char no_connection;
static int always_in_error(void *connection) {
    (void)connection;
    return 1; /* XCB_CONN_ERROR */
}
static void nothing_to_close(void *connection) { (void)connection; }

static void open_library(void) {
    void *library = dlopen("libxcb.so.1", RTLD_NOW | RTLD_LOCAL);
    int whole = library != NULL;
#define FIND(name) \
    if (whole && !(name##_there = dlsym(library, #name))) \
        whole = 0;
    EACH(FIND)
    if (whole)
        connect_there = (connect_function)dlsym(library, "xcb_connect");
    if (connect_there)
        return;
    fprintf(stderr, "teto: X11 cannot be used: %s\n", dlerror());
    xcb_connection_has_error_there = (void *)always_in_error;
    xcb_disconnect_there = (void *)nothing_to_close;
}

__attribute__((visibility("hidden"))) void *xcb_connect(const char *display, int *screen) {
    static pthread_once_t once = PTHREAD_ONCE_INIT;
    pthread_once(&once, open_library);
    return connect_there ? connect_there(display, screen) : &no_connection;
}
