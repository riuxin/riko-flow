#include "whisper.h"
#include "ggml-backend.h"
#include <stdio.h>
#include <stdlib.h>
#include <io.h>
#include <fcntl.h>
#include <string.h>
#include "decode.h"
int main(void){
 _setmode(0,_O_BINARY);_setmode(1,_O_BINARY);
 int chosen=-1,index=0; for(size_t i=0;i<ggml_backend_dev_count();i++){enum ggml_backend_dev_type type=ggml_backend_dev_type(ggml_backend_dev_get(i)); if(type==GGML_BACKEND_DEVICE_TYPE_GPU){chosen=index;break;} if(type==GGML_BACKEND_DEVICE_TYPE_IGPU){chosen=0;index++;}} if(chosen<0)return 9;
 struct whisper_context_params opts=whisper_context_default_params();
 opts.use_gpu=true;opts.gpu_device=chosen; if(getenv("RIKO_GPU")) opts.gpu_device=atoi(getenv("RIKO_GPU"));
 struct whisper_context *ctx=whisper_init_from_file_with_params(getenv("RIKO_MODEL")&&*getenv("RIKO_MODEL")?getenv("RIKO_MODEL"):"../tiny.bin",opts);
 if(!ctx)return 1;
 return serve(ctx);
}
