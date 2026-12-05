#include <stddef.h>
static bool ready(const char *text) {
    return text != NULL && text[0] != '\0'; /* nonempty */
}
