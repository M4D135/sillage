#include <vlc/vlc.h>
#include <stdio.h>
#include <stdlib.h>
#include <stdint.h>
#include <unistd.h>
static void pcm(void *ctx,const void *in,unsigned count,int64_t pts) {
 (void)pts;
 unsigned channels=*(unsigned*)ctx;
 if(fwrite(in,sizeof(int16_t)*channels,count,stdout)!=count)abort();
}
int main(int argc,char **argv){
 if(argc!=3)return 1;
 unsigned channels=atoi(argv[2]);
 if(channels!=2 && channels!=6 && channels!=8)return 2;
 const char* args[]={"--ignore-config","--no-metadata-network-access","--quiet","--no-video","--no-spu","--no-osd"};
 libvlc_instance_t *vlc=libvlc_new(6,args);
 if(!vlc)return 3;
 fprintf(stderr,"%s\n", libvlc_get_version());
 libvlc_media_t *m=libvlc_media_new_path(vlc,argv[1]);
 if(!m)return 4;
 libvlc_media_player_t *p=libvlc_media_player_new_from_media(m);
 if(!p)return 5;
 libvlc_audio_set_callbacks(p,pcm,NULL,NULL,NULL,NULL,&channels);
 libvlc_audio_set_format(p,"S16N",48000,channels);
 if(libvlc_media_player_play(p))return 6;
 libvlc_state_t state=libvlc_NothingSpecial;
 for(int k=0;k<1000;k++) {
   usleep(10000);state=libvlc_media_player_get_state(p);
   if(state==libvlc_Ended||state==libvlc_Error)break;
 }
 libvlc_media_player_stop(p);
 libvlc_media_player_release(p);
 libvlc_media_release(m);
 libvlc_release(vlc);
 return state!=libvlc_Ended;
}
