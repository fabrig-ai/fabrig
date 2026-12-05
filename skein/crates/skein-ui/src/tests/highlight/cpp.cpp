auto view(const void* value) {
    return reinterpret_cast<const char*>(value); // view as text
}
