# Optional list ranker

The Windows release uses local rules by default. This experimental worker ranks up to four layouts using an NVIDIA GPU, a compatible Vulkan llama.cpp runtime and a local Qwen-compatible instruction model. It cannot replace the candidate text.

From an x64 Visual Studio developer prompt, run `build.cmd` in this folder. Deploy the resulting `FlowRank.exe`, matching llama.cpp and ggml runtime DLLs, and a compatible model named `formatter.gguf` under the installed app's `formatter` directory. Only use trusted binaries. Runtime libraries and model weights are not included. If the worker is unavailable or late, the app uses the default layout.

The header files and interface declarations are derived from [llama.cpp](https://github.com/ggml-org/llama.cpp). See LICENSE-llama.
