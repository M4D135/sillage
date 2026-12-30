#include <vlc/vlc.h>
int main(void) {
 const char *args[]={"--ignore-config","--no-metadata-network-access","--quiet","--reset-plugins-cache"};
 libvlc_instance_t *vlc=libvlc_new(4,args);
 if (!vlc) return 1;
 libvlc_release(vlc);
}
