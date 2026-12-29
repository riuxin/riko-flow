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
 ggml_backend_load_all_from_path(".");
 struct whisper_context_params opts=whisper_context_default_params();
 opts.use_gpu=true;
 struct whisper_context *ctx=whisper_init_from_file_with_params(getenv("RIKO_MODEL")&&*getenv("RIKO_MODEL")?getenv("RIKO_MODEL"):"tiny.bin",opts);
 if(!ctx)return 1;
 return serve(ctx);
}
