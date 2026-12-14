#pragma once

#include <flutter_linux/flutter_linux.h>
#include <gtk/gtk.h>

void rapp_canvas_register(FlBinaryMessenger *messenger, GtkOverlay *overlay,
                          GtkWindow *main);
