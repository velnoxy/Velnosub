#include "libaegisub/dispatch.h"

#include <stdexcept>
#include <thread>
#include <vector>

int main() {
    agi::dispatch::InitInline();
    auto queue = agi::dispatch::Create();
    int count = 0;
    queue->Sync([&] {
        queue->Sync([&] { ++count; });
    });
    std::vector<std::thread> workers;
    for (int i = 0; i < 4; ++i) {
        workers.emplace_back([&] {
            for (int j = 0; j < 1000; ++j)
                queue->Async([&] { ++count; });
        });
    }
    for (auto &worker : workers) worker.join();
    agi::dispatch::Background().Sync([&] { ++count; });
    agi::dispatch::Main().Sync([&] { ++count; });
    if (count != 4003) return 1;
    try {
        queue->Sync([] { throw std::runtime_error("expected"); });
        return 2;
    } catch (const std::runtime_error &) {}
    return 0;
}
