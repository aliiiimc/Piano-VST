import os,sys
S=sys.argv[1]
def t(path,inst): 
    os.makedirs(os.path.dirname(path),exist_ok=True)
    open(path,'w').write(f"--- !tapi-tbd\ntbd-version: 4\ntargets: [ x86_64-macos, arm64-macos, arm64e-macos ]\ninstall-name: '{inst}'\n...\n")
for f in 'AppKit Foundation CoreFoundation CoreGraphics CoreVideo CoreAudio CoreMIDI AudioToolbox AudioUnit Carbon Cocoa ApplicationServices QuartzCore Metal IOKit OpenGL CoreData CoreServices ColorSync Security CoreImage UniformTypeIdentifiers CoreText IOSurface'.split():
    v='C' if f in('AppKit','Foundation') else 'A'
    i=f'/System/Library/Frameworks/{f}.framework/Versions/{v}/{f}'
    t(f'{S}/System/Library/Frameworks/{f}.framework/{f}.tbd',i)
t(S+'/usr/lib/libobjc.tbd','/usr/lib/libobjc.A.dylib'); t(S+'/usr/lib/libiconv.tbd','/usr/lib/libiconv.2.dylib')
for n in('c','m'):
    p=f'{S}/usr/lib/lib{n}.tbd'
    if not os.path.exists(p): os.symlink('libSystem.tbd',p)
