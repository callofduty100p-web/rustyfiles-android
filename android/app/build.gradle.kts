plugins {
    id("com.android.application")
}

android {
    namespace = "dev.rustyfiles.android"
    compileSdk = 35

    defaultConfig {
        applicationId = "dev.rustyfiles.android"
        minSdk = 29
        targetSdk = 35
        versionCode = 2
        versionName = "0.1.0-wp9-ui"
        ndk {
            abiFilters += listOf("arm64-v8a", "x86_64")
        }
    }

    sourceSets["main"].jniLibs.srcDirs("src/main/jniLibs")

    buildTypes {
        debug {
            isMinifyEnabled = false
        }
        release {
            isMinifyEnabled = false
            signingConfig = signingConfigs.getByName("debug")
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    lint {
        abortOnError = false
    }
}
