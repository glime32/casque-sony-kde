# make                  compile dans build/
# sh installer.sh       compile et installe
QT := $(shell pkg-config --cflags --libs Qt6Quick Qt6Network Qt6DBus KF6PulseAudioQt)
OUT := build

all: $(OUT)/bin/casque-appli $(OUT)/share/casque-appli/lignes.frag.qsb

$(OUT)/bin/casque-appli: main.cpp
	mkdir -p $(OUT)/bin
	/usr/lib/qt6/moc main.cpp -o $(OUT)/main.moc
	g++ -std=c++20 -O2 -fPIC -Wall -I$(OUT) main.cpp -o $@ $(QT)

$(OUT)/share/casque-appli/lignes.frag.qsb: qml/lignes.frag $(wildcard qml/*.qml)
	mkdir -p $(@D)
	cp qml/*.qml fr.glime.casque.svg $(@D)/
	/usr/lib/qt6/bin/qsb --qt6 qml/lignes.frag -o $@

.PHONY: all
