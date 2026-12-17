cmake_minimum_required(VERSION 3.13)
project(runner LANGUAGES CXX)

# Define the application target. To change its name, change BINARY_NAME in the
# top-level CMakeLists.txt, not the value here, or `flutter run` will no longer
# work.
#
# Any new source files that you add to the application should be added here.
add_executable(${BINARY_NAME}
  "main.cc"
  "my_application.cc"
  "rapp_canvas.cc"
  "rapp_desktop.cc"
  "rapp_windows.cc"
  "rapp_candidates.cc"
  "rapp_flutter_candidates.cc"
  "rapp_secure_input.cc"
  "rapp_candidates_gtk.cc"
  "${FLUTTER_MANAGED_DIR}/generated_plugin_registrant.cc"
)

# Apply the standard set of build settings. This can be removed for applications
# that need different build settings.
apply_standard_settings(${BINARY_NAME})
target_compile_features(${BINARY_NAME} PRIVATE cxx_std_17)

# Add preprocessor definitions for the application ID.
add_definitions(-DAPPLICATION_ID="${APPLICATION_ID}")

# Add dependency libraries. Add any application-specific dependencies here.
target_link_libraries(${BINARY_NAME} PRIVATE flutter)
target_link_libraries(${BINARY_NAME} PRIVATE PkgConfig::GTK)
target_link_libraries(${BINARY_NAME} PRIVATE ${CMAKE_DL_LIBS})

target_include_directories(${BINARY_NAME} PRIVATE
  "${CMAKE_SOURCE_DIR}"
  "${CMAKE_SOURCE_DIR}/../desktop"
)

# Optional WebKitGTK project canvas shell loaded at runtime via dlopen.
add_library(rapp_canvas_web SHARED
  "canvas/rapp_canvas_web.cc"
)
set_target_properties(rapp_canvas_web PROPERTIES
  OUTPUT_NAME "rapp_canvas"
  INSTALL_RPATH "$ORIGIN"
)
apply_standard_settings(rapp_canvas_web)
target_compile_features(rapp_canvas_web PRIVATE cxx_std_17)
target_link_libraries(rapp_canvas_web PRIVATE flutter PkgConfig::GTK PkgConfig::WEBKIT)
target_include_directories(rapp_canvas_web PRIVATE
  "${CMAKE_SOURCE_DIR}"
  "${CMAKE_SOURCE_DIR}/../desktop"
)
