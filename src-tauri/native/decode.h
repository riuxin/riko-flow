#pragma once
static int serve(struct whisper_context *ctx){
 puts("ready");fflush(stdout);
 int n;
 while(fread(&n,4,1,stdin)==1){
 // Zero requests a wider search for this clip only. Older clients send
 // the sample count or prompt length directly.
 bool careful=n==0;
 if(careful && fread(&n,4,1,stdin)!=1)return 2;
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
 struct whisper_full_params p=whisper_full_default_params(
     careful ? WHISPER_SAMPLING_BEAM_SEARCH : WHISPER_SAMPLING_GREEDY);
 if(careful)p.beam_search.beam_size=3;
 // Short utterances have too little acoustic context for a long prompt.
 p.initial_prompt=n>=17600 && prompt[0]?prompt:NULL;
 p.n_threads=4;p.no_context=true;p.no_timestamps=n>=40000;p.language=getenv("RIKO_LANG")?getenv("RIKO_LANG"):"en";p.translate=getenv("RIKO_TRANSLATE")&&*getenv("RIKO_TRANSLATE")==49;p.greedy.best_of=1;
 p.print_progress=p.print_realtime=p.print_timestamps=p.print_special=false;
 p.temperature_inc=0;p.suppress_nst=true;
 // Let Whisper predict the end time of a short word instead of filling
 // the segment with copies until the token limit. Timestamps stay internal.
 if(n<16000*12){p.single_segment=true;p.audio_ctx=n<40000?320:768;p.max_tokens=12+n/1600;}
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
