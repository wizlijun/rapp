#pragma once

#include <flutter_linux/flutter_linux.h>
#include <gtk/gtk.h>
#include <webkit2/webkit2.h>

extern "C" {
void rapp_canvas_web_register(FlBinaryMessenger *messenger, GtkOverlay *overlay,
                              GtkWindow *main);
WebKitWebView *rapp_canvas_web_view_for_test(const char *id);
}
