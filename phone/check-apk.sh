#!/usr/bin/env bash
#
# Checks what no build of the phone app fails on: the native libraries in its APK, Swarmed's own
# from crates/phone-ffi and those that dependencies bring, and the oldest WebView that the real app
# shows a host's page in.
#
#   phone/check-apk.sh <apk>
#
# - The APK is for exactly two kinds of processor: arm64-v8a, which phones have, and x86_64, which
#   emulators on PCs have. A dependency that brings one more would have Android install the app
#   there, without Swarmed's library, and it could not start.
# - Swarmed's library is there for both.
# - Every library loads on a device whose memory is in pages of 16 KB, as newer phones' is: each of
#   its parts that Android loads is aligned to that, and so is its place in the APK.
# - The real app has the lowest WebView that is written here, the first that goes by the app's list of
#   what the page may connect to. A test build has a lower one, so that an emulator with an older
#   WebView will do, and that number is never to ship.
#
# It says all it finds, a library by its name, and changes nothing.

set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
abis="arm64-v8a x86_64"
ours=libswarmed_phone_ffi.so
page=16384
app=dev.kauneckas.swarmed
lowest_webview=152

fail() {
    echo "FAIL: $*" >&2
    exit 1
}

if [ $# -ne 1 ] || [ ! -f "$1" ]; then
    fail "usage: phone/check-apk.sh <apk>"
fi
apk="$1"

# shellcheck source=phone/sdk.sh
source "${here}/sdk.sh"

build_tools="$(sdk_version buildToolsVersion)"
ndk="$(sdk_version ndkVersion)"
zipalign="${sdk}/build-tools/${build_tools}/zipalign"
[ -x "${zipalign}" ] ||
    fail "there is no zipalign ${build_tools} in ${sdk}. Install it: sdkmanager \"build-tools;${build_tools}\""
aapt2="${sdk}/build-tools/${build_tools}/aapt2"
[ -x "${aapt2}" ] ||
    fail "there is no aapt2 ${build_tools} in ${sdk}. Install it: sdkmanager \"build-tools;${build_tools}\""
# The NDK names the folder after the computer it runs on, and has only that one.
readelf="$(echo "${sdk}/ndk/${ndk}"/toolchains/llvm/prebuilt/*/bin/llvm-readelf)"
[ -x "${readelf}" ] ||
    fail "there is no NDK ${ndk} in ${sdk}. Install it: sdkmanager \"ndk;${ndk}\""

work="$(mktemp -d)"
trap 'rm -rf "${work}"' EXIT
wrong=0
say_wrong() {
    echo "FAIL: ${apk}: $*" >&2
    wrong=1
}

mkdir "${work}/lib"
# 11 is unzip's word for an APK with no library in it, which the first check then says.
unzip -q "${apk}" 'lib/*' -d "${work}" 2>"${work}/unzip" || [ $? -eq 11 ] ||
    fail "${apk} could not be unpacked: $(cat "${work}/unzip")"

found="$(cd "${work}/lib" && find . -mindepth 1 -maxdepth 1 | sed 's|^\./||' | sort | xargs)"
[ "${found}" = "${abis}" ] ||
    say_wrong "it has libraries for \"${found}\", and has to have them for \"${abis}\""
for abi in ${abis}; do
    [ -f "${work}/lib/${abi}/${ours}" ] || say_wrong "lib/${abi}/${ours} is not in it"
done

checked=0
while IFS= read -r library; do
    name="${library#"${work}/"}"
    # The last column of a line that begins with LOAD is what that part is aligned to.
    aligned="$("${readelf}" --program-headers --wide "${library}" | awk '$1 == "LOAD" { print $NF }')" ||
        fail "${apk}: ${name} could not be read as a library"
    [ -n "${aligned}" ] || say_wrong "${name} has no part that Android loads"
    for one in ${aligned}; do
        if [ "$((one))" -lt "${page}" ]; then
            say_wrong "${name} is aligned to $((one)) bytes, and has to be to ${page}: it does not load where memory is in pages of 16 KB"
            break
        fi
    done
    checked=$((checked + 1))
done < <(find "${work}/lib" -type f | sort)

# Its place in the APK counts only for a library that is not compressed, which Android loads from
# there. zipalign knows, and looks at everything else in the APK too.
if ! "${zipalign}" -c -v -P 16 4 "${apk}" >"${work}/zipalign" 2>&1; then
    say_wrong "zipalign finds what is not in its place in the APK:"
    grep BAD "${work}/zipalign" >&2 || cat "${work}/zipalign" >&2
fi

id="$("${aapt2}" dump packagename "${apk}")" ||
    fail "${apk}: aapt2 could not read whose app it is"
"${aapt2}" dump resources "${apk}" >"${work}/resources" ||
    fail "${apk}: aapt2 could not read its resources"
# A line with the resource's name, then one for each of its values: `() 152`, where a value for some
# phones alone, as for a language, would have words between the brackets.
webview="$(awk '
    $1 == "resource" { ours = $3 == "integer/lowest_webview"; next }
    ours && $1 ~ /^\(/ { print }' "${work}/resources" | xargs)"
if [ "${id}" = "${app}" ]; then
    [ "${webview}" = "() ${lowest_webview}" ] ||
        say_wrong "its lowest WebView is \"${webview}\", and has to be \"() ${lowest_webview}\": integer/lowest_webview in phone/android/app/src/main/res/values/webview.xml"
elif [[ ! "${webview}" =~ ^\(\)\ [0-9]+$ ]]; then
    say_wrong "its lowest WebView is \"${webview}\", and has to be one number"
fi

[ "${wrong}" -eq 0 ] || exit 1
echo "OK: ${apk}: ${checked} libraries for ${abis// / and }, each with ${ours}, all for pages of 16 KB, and a host's page from WebView ${webview#() } on"
