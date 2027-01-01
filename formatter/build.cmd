@echo off
where cl.exe >nul 2>&1 || (echo Use an x64 Visual Studio developer prompt. & exit /b 1)
for %%G in (llama ggml ggml-base) do (
  lib /nologo /def:%%G.def /machine:x64 /out:%%G.lib || exit /b 1
)
cl /nologo /std:c++17 /EHsc /O2 /wd4996 /DLLAMA_SHARED /DGGML_SHARED rank.cpp llama.lib ggml.lib ggml-base.lib /Fe:FlowRank.exe
