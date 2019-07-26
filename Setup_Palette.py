#imports necassary scripts
import os
import tkinter as tk
import ICLP

#creates setting dictionary
Settings = {}

#assigns loaded settings from dictionary to local vars
def AssignSettings():
	global ROOT_WIDTH
	ROOT_WIDTH = Settings.get('ROOT_WIDTH')
	global ROOT_HEIGHT
	ROOT_HEIGHT = Settings.get('ROOT_HEIGHT')
	global FILLED_COLOUR_BG 
	FILLED_COLOUR_BG = Settings.get('FILLED_COLOUR_BG')
	global FILLED_COLOUR_BORDER 
	FILLED_COLOUR_BORDER = Settings.get('FILLED_COLOUR_BORDER')
	global BUTTON_COLOUR 
	BUTTON_COLOUR = Settings.get('BUTTON_COLOUR')
	global BUTTON_TEXT_COLOUR
	BUTTON_TEXT_COLOUR = Settings.get('BUTTON_TEXT_COLOUR')
	global BUTTON_BORDER_SIZE 
	BUTTON_BORDER_SIZE = Settings.get('BUTTON_BORDER_SIZE')
	global FRAME_COLOUR 
	FRAME_COLOUR = Settings.get('FRAME_COLOUR')
	global FRAME_BORDER_COLOUR 
	FRAME_BORDER_COLOUR = Settings.get('FRAME_BORDER_COLOUR')
	

#opens settings file and loads them to local dictionary
def OpenSettings():
	dir_path = os.path.dirname(os.path.realpath(__file__))

	SettingsDoc = open(dir_path + "/Settings.txt","r")
	for setting in SettingsDoc:
		#print (setting)
		(key, value) = setting.split("\t")
		Settings[key] = value[:-1]
	#print (Settings) 


#saves local settings to settings file
def SaveSettings():
	dir_path = os.path.dirname(os.path.realpath(__file__))

	SettingsDoc = open(dir_path + "/Settings.txt","w")

	for key in Settings:
		SettingsDoc.write(str(key) + "\t" + str(Settings[key]) + "\n")

	print("setting saved")

#assigns changes to local versions of settign and then saves them to settings file
def Apply():
    print ("frameColour is:" + frameColour.get())
    Settings["FRAME_COLOUR"] = frameColour.get()

    print ("frameBorderColour is:" + frameColour.get())
    Settings["FRAME_BORDER_COLOUR"] = frameBorderColour.get()

    SaveSettings()
    ICLP.RefreshFrames()



def ChangePalette():
	SetupPaletteMenu = tk.Tk()
	SetupPaletteMenu.title("Setup Palette")
	SetupPaletteMenu.config(width = 300, height = 500, bg = "white")


	FRAME_COLOUR_LIST = ["grey", "pink", "green"] 

	global frameColour
	frameColour = tk.StringVar(SetupPaletteMenu)
	frameColour.set(FRAME_COLOUR_LIST[0]) # default value

	frameColourMenu = tk.OptionMenu(SetupPaletteMenu, frameColour, *FRAME_COLOUR_LIST)
	frameColourMenu.place(relx = 0.35, rely =0.1, relwidth = 0.3, relheight = 0.1)



	FRAME_BORDER_COLOUR_LIST = ["black", "white", "blue"]

	global frameBorderColour 
	frameBorderColour = tk.StringVar(SetupPaletteMenu)
	frameBorderColour.set(FRAME_BORDER_COLOUR_LIST[0])

	frameColourMenu = tk.OptionMenu(SetupPaletteMenu, frameBorderColour, *FRAME_BORDER_COLOUR_LIST)
	frameColourMenu.place(relx = 0.35, rely =0.3, relwidth = 0.3, relheight = 0.1)



	button = tk.Button(SetupPaletteMenu, text="Apply", command= Apply)
	button.place(relx = 0.35, rely = 0.85, relwidth = 0.3, relheight = 0.1)

	SetupPaletteMenu.mainloop()
