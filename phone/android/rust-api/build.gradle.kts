plugins {
    alias(libs.plugins.android.library)
}

android {
    namespace = "dev.kauneckas.swarmed.rust"
}

dependencies {
    // Its `Flow` is part of the interface.
    api(libs.coroutines.core)
}
