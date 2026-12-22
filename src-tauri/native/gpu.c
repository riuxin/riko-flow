#include "whisper.h"
#include "ggml-backend.h"
#include <stdio.h>
#include <stdlib.h>
#include <io.h>
#include <fcntl.h>
#include <string.h>
int main(void){
 _setmode(0,_O_BINARY);_setmode(1,_O_BINARY);
 int chosen=-1,index=0; for(size_t i=0;i<ggml_backend_dev_count();i++){enum ggml_backend_dev_type type=ggml_backend_dev_type(ggml_backend_dev_get(i)); if(type==GGML_BACKEND_DEVICE_TYPE_GPU){chosen=index;break;} if(type==GGML_BACKEND_DEVICE_TYPE_IGPU){chosen=0;index++;}} if(chosen<0)return 9;
 struct whisper_context_params opts=whisper_context_default_params();
 opts.use_gpu=true;opts.gpu_device=chosen; if(getenv("RIKO_GPU")) opts.gpu_device=atoi(getenv("RIKO_GPU"));
 struct whisper_context *ctx=whisper_init_from_file_with_params(getenv("RIKO_MODEL")&&*getenv("RIKO_MODEL")?getenv("RIKO_MODEL"):"../tiny.bin",opts);
 if(!ctx)return 1;
 puts("ready");fflush(stdout);
 int n;
 while(fread(&n,4,1,stdin)==1){
 // A negative length prefixes one UTF-8 vocabulary hint before the sample count.
 char prompt[1025]={0};
 if(n<0){
    if(n < -1024)return 2;
    size_t bytes=(size_t)(-n);
    if(fread(prompt,1,bytes,stdin)!=bytes||fread(&n,4,1,stdin)!=1)return 2;
 }
 if(n<=0||n>28800000)return 2;
 float *pcm=calloc(n+8000,sizeof(float));
 if(!pcm||fread(pcm,sizeof(float),n,stdin)!=(size_t)n)return 2;
 struct whisper_full_params p=whisper_full_default_params(WHISPER_SAMPLING_GREEDY);
 p.initial_prompt=prompt[0]?prompt:NULL;
 p.n_threads=4;p.no_context=true;p.no_timestamps=true;p.language=getenv("RIKO_LANG")?getenv("RIKO_LANG"):"en";p.translate=getenv("RIKO_TRANSLATE")&&*getenv("RIKO_TRANSLATE")==49;p.greedy.best_of=1;
 p.print_progress=p.print_realtime=p.print_timestamps=p.print_special=false;
 p.temperature_inc=0;p.suppress_nst=true;
 if(n<16000*12){p.single_segment=true;p.audio_ctx=n<40000?384:768;p.max_tokens=12+n/1600;}
 if(whisper_full(ctx,p,pcm,n+8000))return 3;
 free(pcm);
 for(int i=0;i<whisper_full_n_segments(ctx);i++){
 const char *s=whisper_full_get_segment_text(ctx,i);
 while(*s){putchar(*s=='\n'||*s=='\r'?' ':*s);s++;}
 }
 putchar('\n');fflush(stdout);
 }
 whisper_free(ctx);
 return 0;
}
