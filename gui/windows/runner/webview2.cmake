# Fetches and verifies the pinned Microsoft.Web.WebView2 NuGet package (canvas plan D, DD7)
# and exposes its headers, static loader library, and BSD-3-Clause license.
#
# Set RAPP_WEBVIEW2_NUPKG to a local .nupkg path to skip the network download.
set(RAPP_WEBVIEW2_VERSION "1.0.4370.26")
set(RAPP_WEBVIEW2_SHA256 "1c0dacac84b70109b3fd42f90c53a0ba942abc3a87590d7a4e0ccd86e4a06cf4")
set(RAPP_WEBVIEW2_URL
  "https://api.nuget.org/v3-flatcontainer/microsoft.web.webview2/${RAPP_WEBVIEW2_VERSION}/microsoft.web.webview2.${RAPP_WEBVIEW2_VERSION}.nupkg"
)

set(_wv2_dir "${CMAKE_BINARY_DIR}/webview2")
set(_wv2_extract "${_wv2_dir}/sdk-${RAPP_WEBVIEW2_VERSION}")

if(DEFINED ENV{RAPP_WEBVIEW2_NUPKG} AND NOT "$ENV{RAPP_WEBVIEW2_NUPKG}" STREQUAL "")
  set(_wv2_nupkg "$ENV{RAPP_WEBVIEW2_NUPKG}")
  if(NOT EXISTS "${_wv2_nupkg}")
    message(FATAL_ERROR "RAPP_WEBVIEW2_NUPKG does not exist: ${_wv2_nupkg}")
  endif()
else()
  set(_wv2_nupkg "${_wv2_dir}/Microsoft.Web.WebView2.${RAPP_WEBVIEW2_VERSION}.nupkg")
  file(MAKE_DIRECTORY "${_wv2_dir}")
  set(_need_download TRUE)
  if(EXISTS "${_wv2_nupkg}")
    file(SHA256 "${_wv2_nupkg}" _existing_sha)
    if("${_existing_sha}" STREQUAL "${RAPP_WEBVIEW2_SHA256}")
      set(_need_download FALSE)
    else()
      file(REMOVE "${_wv2_nupkg}")
    endif()
  endif()
  if(_need_download)
    message(STATUS "Downloading Microsoft.Web.WebView2 ${RAPP_WEBVIEW2_VERSION}...")
    file(DOWNLOAD "${RAPP_WEBVIEW2_URL}" "${_wv2_nupkg}"
      EXPECTED_HASH "SHA256=${RAPP_WEBVIEW2_SHA256}"
      SHOW_PROGRESS
      STATUS _dl_status
    )
    list(GET _dl_status 0 _dl_code)
    list(GET _dl_status 1 _dl_msg)
    if(NOT _dl_code EQUAL 0)
      file(REMOVE "${_wv2_nupkg}")
      message(FATAL_ERROR
        "Failed to download Microsoft.Web.WebView2 ${RAPP_WEBVIEW2_VERSION}: ${_dl_msg}. "
        "You can download ${RAPP_WEBVIEW2_URL} manually and set RAPP_WEBVIEW2_NUPKG to its path.")
    endif()
  endif()
endif()

file(SHA256 "${_wv2_nupkg}" _actual_sha)
if(NOT "${_actual_sha}" STREQUAL "${RAPP_WEBVIEW2_SHA256}")
  message(FATAL_ERROR
    "Microsoft.Web.WebView2 ${RAPP_WEBVIEW2_VERSION} SHA-256 mismatch for ${_wv2_nupkg}:\n"
    "  expected: ${RAPP_WEBVIEW2_SHA256}\n"
    "  actual:   ${_actual_sha}")
endif()

string(TOUPPER "${CMAKE_GENERATOR_PLATFORM}" _wv2_gen_plat)
string(TOUPPER "${CMAKE_SYSTEM_PROCESSOR}" _wv2_sys_proc)
if(_wv2_gen_plat STREQUAL "ARM64" OR _wv2_sys_proc MATCHES "ARM64|AARCH64")
  set(_wv2_arch "arm64")
else()
  set(_wv2_arch "x64")
endif()

set(_wv2_include "${_wv2_extract}/build/native/include")
set(_wv2_lib "${_wv2_extract}/build/native/${_wv2_arch}/WebView2LoaderStatic.lib")
set(_wv2_license "${_wv2_extract}/LICENSE.txt")

if(NOT EXISTS "${_wv2_include}/WebView2.h" OR NOT EXISTS "${_wv2_lib}" OR NOT EXISTS "${_wv2_license}")
  file(MAKE_DIRECTORY "${_wv2_extract}")
  file(ARCHIVE_EXTRACT
    INPUT "${_wv2_nupkg}"
    DESTINATION "${_wv2_extract}"
    PATTERNS
      "build/native/include/*"
      "build/native/${_wv2_arch}/WebView2LoaderStatic.lib"
      "LICENSE.txt"
  )
endif()

if(NOT EXISTS "${_wv2_include}/WebView2.h")
  message(FATAL_ERROR "WebView2.h missing after extract in ${_wv2_include}")
endif()
if(NOT EXISTS "${_wv2_lib}")
  message(FATAL_ERROR "WebView2LoaderStatic.lib missing after extract at ${_wv2_lib}")
endif()
if(NOT EXISTS "${_wv2_license}")
  message(FATAL_ERROR "LICENSE.txt missing after extract at ${_wv2_license}")
endif()

set(RAPP_WEBVIEW2_INCLUDE "${_wv2_include}" CACHE INTERNAL "WebView2 SDK include directory")
set(RAPP_WEBVIEW2_LIB "${_wv2_lib}" CACHE INTERNAL "WebView2 static loader library")
set(RAPP_WEBVIEW2_LICENSE "${_wv2_license}" CACHE INTERNAL "WebView2 SDK LICENSE.txt")
