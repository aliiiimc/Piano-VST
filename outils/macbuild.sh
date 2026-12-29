L=$(find $(rustc --print sysroot) -path '*/bin/rust-lld'); S=$W/sdk
b(){ SDKROOT=$S MACOSX_DEPLOYMENT_TARGET=11.0 RUSTFLAGS="-C linker=$L -C linker-flavor=ld64.lld -C link-arg=-undefined -C link-arg=dynamic_lookup -C link-arg=-syslibroot -C link-arg=$S" cargo build --release --bin Tine73 --target $1 --target-dir target/mac-$1 > $W/$1.log 2>&1; echo "$1 $?"; grep -E '^error|lld: (error|warning)|warning:|Finished' $W/$1.log | cut -c1-300 | sort | uniq -c | tail -20; }
b aarch64-apple-darwin & b x86_64-apple-darwin & wait
