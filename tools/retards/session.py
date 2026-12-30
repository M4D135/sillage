import ctypes as C,sys
cg=C.CDLL('/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics')
cf=C.CDLL('/System/Library/Frameworks/CoreFoundation.framework/CoreFoundation')
cg.CGSessionCopyCurrentDictionary.restype=C.c_void_p
cf.CFDictionaryGetValue.argtypes=[C.c_void_p,C.c_void_p]
cf.CFDictionaryGetValue.restype=C.c_void_p
cf.CFStringCreateWithCString.argtypes=[C.c_void_p,C.c_char_p,C.c_int]
cf.CFStringCreateWithCString.restype=C.c_void_p
session=cg.CGSessionCopyCurrentDictionary()
assert session
def yes(key):
 v=cf.CFDictionaryGetValue(session,cf.CFStringCreateWithCString(None,key.encode(),0x8000100))
 return v==C.c_void_p.in_dll(cf,'kCFBooleanTrue').value
lock=yes("CGSSessionScreenIsLocked")
active=yes("kCGSSessionOnConsoleKey")
print("Session active",active,"verrouillée",lock)
sys.exit(int(not active or lock))
