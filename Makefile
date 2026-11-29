# hyprbsd-update's builds and checks, for FreeBSD's make.
#
#   make            the window (cargo)
#   make install    what make built, under DESTDIR and PREFIX
#   make dist       hyprbsd-update-<version>.tar.gz in CARGO_TARGET_DIR, from
#                   the tag v<version>
#   make check      rustfmt's check, the tests (the fonts' path again under
#                   another LOCALBASE), clippy and tests/install-test.sh
#   make deny       cargo-deny: the crates' licences, RustSec's advisories,
#                   duplicate versions and sources (deny.toml)
#   make clean      cargo's build output
#
# make takes LOCALBASE, where the window finds Noto's fonts, /usr/local unless
# set. make install takes PREFIX, /usr/local unless set, and DESTDIR. The
# window runs hyprbsd's libexec/hyprbsd/update from the prefix it's
# installed in.
#
# SPDX-License-Identifier: BSD-2-Clause

CARGO?=		cargo
PREFIX?=	/usr/local
LOCALBASE?=	/usr/local
CARGO_TARGET_DIR?=	${.CURDIR}/target
MANIFEST=	${.CURDIR}/Cargo.toml
VERSION!=	sed -n '/^\[package\]/,/^\[/s/^version = "\(.*\)"/\1/p' ${MANIFEST}

# check's build of the fonts' path under another LOCALBASE.
OTHER_LOCALBASE=	/opt/packages
OTHER_TARGET=	${.CURDIR}/target/paths

.PHONY: all install dist check deny clean

all:
	env HYPRBSD_UPDATE_LOCALBASE=${LOCALBASE} CARGO_TARGET_DIR=${CARGO_TARGET_DIR} \
		${CARGO} build --release --manifest-path ${MANIFEST}

install:
	${INSTALL} -d -m 755 ${DESTDIR}${PREFIX}/bin
	${INSTALL} -m 555 ${CARGO_TARGET_DIR}/release/hyprbsd-update ${DESTDIR}${PREFIX}/bin/hyprbsd-update

dist:
	mkdir -p ${CARGO_TARGET_DIR}
	git -C ${.CURDIR} archive --format=tar.gz --prefix=hyprbsd-update-${VERSION}/ \
		-o ${CARGO_TARGET_DIR}/hyprbsd-update-${VERSION}.tar.gz v${VERSION}

check:
	${CARGO} fmt --check --manifest-path ${MANIFEST}
	env HYPRBSD_UPDATE_LOCALBASE=${LOCALBASE} ${CARGO} test --locked --manifest-path ${MANIFEST}
	env HYPRBSD_UPDATE_LOCALBASE=${OTHER_LOCALBASE} ${CARGO} test --locked --manifest-path ${MANIFEST} \
		--bin hyprbsd-update --target-dir ${OTHER_TARGET} -- --exact run::tests::noto_is_under_the_build_s_localbase | \
		grep '^test result: ok. 1 passed'
	${CARGO} clippy --all-targets --locked --manifest-path ${MANIFEST} -- -D warnings
	${.CURDIR}/tests/install-test.sh

deny:
	${CARGO} deny --manifest-path ${MANIFEST} check

clean:
	${CARGO} clean --manifest-path ${MANIFEST}
